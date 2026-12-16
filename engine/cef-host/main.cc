// Rowser CEF content host (spike, protocol v1).
//
// A real CEF/Chromium embedder that speaks the HostOp line-delimited JSON
// protocol from rust/crates/rowser-engine/src/content_host.rs on stdin/stdout.
//
// Honest scope of this spike:
//   - hello, open_tab, attach_tab, tabs, close_tab, navigate, read
//     (url/title/body text, and "#id" element text via VisitDOM when it works),
//     act (fill/click on "#id" selectors: DOM existence check, then JS),
//     ax_snapshot (honest Unsupported: no accessibility handler wired yet),
//     shutdown.
//   - Windowless (off-screen) rendering; paint buffers are ignored on purpose:
//     this host never reads, logs or forwards page pixels or page strings
//     outside the protocol answers.
//   - Tab ids are host-local i64 handles. One process, one profile.
//
// Build: see Makefile in this directory (needs CEF_ROOT + CEF_WRAPPER).

#include <atomic>
#include <cstdint>
#include <cstdio>
#include <cstring>
#include <iostream>
#include <map>
#include <memory>
#include <mutex>
#include <string>
#include <thread>

#include "include/cef_app.h"
#include "include/cef_browser.h"
#include "include/cef_client.h"
#include "include/cef_command_line.h"
#include "include/cef_display_handler.h"
#include "include/cef_life_span_handler.h"
#include "include/cef_load_handler.h"
#include "include/cef_parser.h"
#include "include/cef_render_handler.h"
#include "include/cef_task.h"
#include "include/cef_values.h"
#include "include/cef_version.h"
#include "include/cef_v8.h"
#include "include/wrapper/cef_helpers.h"
#include "include/wrapper/cef_message_router.h"

namespace {

constexpr uint32_t kProtocolVersion = 1;
constexpr const char* kHostName = "rowser-cef-host-spike";

// ---------------------------------------------------------------------------
// Output: one JSON line per answer, serialized by libcef's own JSON writer.
// ---------------------------------------------------------------------------

std::mutex g_out_mutex;

void WriteFrame(const CefRefPtr<CefDictionaryValue>& frame) {
  CefRefPtr<CefValue> value = CefValue::Create();
  value->SetDictionary(frame);
  std::string line = CefWriteJSON(value, JSON_WRITER_DEFAULT).ToString();
  std::lock_guard<std::mutex> lock(g_out_mutex);
  std::fwrite(line.data(), 1, line.size(), stdout);
  std::fputc('\n', stdout);
  std::fflush(stdout);
}

// One answer. The Rust boundary defines `HostFrame { id, result }` with
// `HostResult` internally tagged by "result", so the wire shape is nested:
//   {"id":N,"result":{"result":"hello","protocol":1,"name":"..."}}
struct Answer {
  uint64_t id;
  CefRefPtr<CefDictionaryValue> result;

  Answer(uint64_t request_id, const char* kind) : id(request_id), result(CefDictionaryValue::Create()) {
    result->SetString("result", kind);
  }

  void Emit() {
    CefRefPtr<CefDictionaryValue> frame = CefDictionaryValue::Create();
    // Protocol ids are u64; answered as JSON integers while they fit libcef's
    // int-based dictionary values (requests are serialized and small).
    frame->SetInt("id", static_cast<int>(id));
    frame->SetDictionary("result", result);
    WriteFrame(frame);
  }
};

void AnswerError(uint64_t id, const std::string& kind, const std::string& key, const std::string& value) {
  Answer answer(id, "error");
  CefRefPtr<CefDictionaryValue> error = CefDictionaryValue::Create();
  error->SetString("kind", kind);
  if (!key.empty()) {
    error->SetString(key, value);
  }
  answer.result->SetDictionary("error", error);
  answer.Emit();
}

void ErrUnavailable(uint64_t id, const std::string& reason) {
  AnswerError(id, "unavailable", "reason", reason);
}
void ErrMalformed(uint64_t id, const std::string& reason) {
  AnswerError(id, "malformed", "reason", reason);
}
void ErrUnsupported(uint64_t id, const std::string& what) {
  AnswerError(id, "unsupported", "what", what);
}
void ErrUnknownTab(uint64_t id, int64_t tab) {
  Answer answer(id, "error");
  CefRefPtr<CefDictionaryValue> error = CefDictionaryValue::Create();
  error->SetString("kind", "unknown_tab");
  error->SetInt("tab", static_cast<int>(tab));
  answer.result->SetDictionary("error", error);
  answer.Emit();
}

// A JSON-quoted string, used to build the small JS snippets safely.
std::string JsonQuote(const std::string& text) {
  CefRefPtr<CefValue> value = CefValue::Create();
  value->SetString(text);
  return CefWriteJSON(value, JSON_WRITER_DEFAULT).ToString();
}

// ---------------------------------------------------------------------------
// Host state. Every mutation happens on the CEF UI thread.
// ---------------------------------------------------------------------------

struct TabEntry {
  int64_t id = 0;
  CefRefPtr<CefBrowser> browser;
  std::string title;
  bool loaded = false;
  bool closing = false;
  // Pending navigate request id (0 = none), target URL and whether a main
  // frame load started after the request (the initial about:blank load must
  // not answer it).
  uint64_t navigate_request = 0;
  std::string navigate_target;
  bool navigate_started = false;
  // Pending close_tab request id (0 = none).
  uint64_t close_request = 0;
};

class ShutdownTickTask;

class HostState {
 public:
  std::map<int64_t, TabEntry> tabs;
  int64_t next_tab = 1;
  uint64_t next_document = 1;
  bool shutting_down = false;
  int shutdown_ticks = 0;

  TabEntry* Find(int64_t id) {
    auto it = tabs.find(id);
    return it == tabs.end() ? nullptr : &it->second;
  }

  void Remove(int64_t id) { tabs.erase(id); }

  int64_t Add(CefRefPtr<CefBrowser> browser) {
    int64_t id = next_tab++;
    TabEntry entry;
    entry.id = id;
    entry.browser = browser;
    tabs[id] = entry;
    return id;
  }

  void OnLoadStart(int64_t tab) {
    TabEntry* entry = Find(tab);
    if (entry != nullptr && entry->navigate_request != 0) {
      entry->navigate_started = true;
    }
  }

  void OnLoadEnd(int64_t tab, int http_status) {
    TabEntry* entry = Find(tab);
    if (entry == nullptr) {
      return;
    }
    entry->loaded = true;
    if (entry->navigate_request == 0) {
      return;
    }
    std::string url = entry->browser->GetMainFrame()->GetURL().ToString();
    // Ignore the tail of a load that began before the navigate request, and
    // the initial about:blank commit when the target is a real page.
    if (!entry->navigate_started) {
      return;
    }
    if (url == "about:blank" && entry->navigate_target != "about:blank") {
      return;
    }
    uint64_t request = entry->navigate_request;
    entry->navigate_request = 0;
    entry->navigate_started = false;
    Answer answer(request, "navigated");
    CefRefPtr<CefDictionaryValue> navigation = CefDictionaryValue::Create();
    navigation->SetString("url", url);
    navigation->SetInt("document", static_cast<int>(next_document++));
    answer.result->SetDictionary("navigation", navigation);
    answer.Emit();
  }

  void OnLoadError(int64_t tab, int error_code) {
    TabEntry* entry = Find(tab);
    if (entry == nullptr || entry->navigate_request == 0) {
      return;
    }
    // -3 is ERR_ABORTED: a previous load was superseded by this navigation.
    // The new load will report its own end or error.
    if (error_code == -3) {
      return;
    }
    uint64_t request = entry->navigate_request;
    entry->navigate_request = 0;
    ErrUnavailable(request, "the page did not load (net error " + std::to_string(error_code) + ")");
  }

  void BeginShutdown() {
    shutting_down = true;
    for (auto& pair : tabs) {
      TabEntry& entry = pair.second;
      if (!entry.closing) {
        entry.closing = true;
        entry.browser->GetHost()->CloseBrowser(true);
      }
    }
    CheckShutdown();
  }

  void CheckShutdown();
};

HostState* g_state = nullptr;
CefRefPtr<CefMessageRouterBrowserSide> g_router_browser;
std::atomic<uint64_t> g_paint_count{0};

class ShutdownTickTask : public CefTask {
 public:
  void Execute() override { g_state->CheckShutdown(); }
  IMPLEMENT_REFCOUNTING(ShutdownTickTask);
};

void HostState::CheckShutdown() {
  if (!tabs.empty() && shutdown_ticks < 100) {
    ++shutdown_ticks;
    CefPostDelayedTask(TID_UI, new ShutdownTickTask(), 50);
    return;
  }
  CefQuitMessageLoop();
}

// ---------------------------------------------------------------------------
// Client handlers.
// ---------------------------------------------------------------------------

class HostClient : public CefClient,
                   public CefLifeSpanHandler,
                   public CefLoadHandler,
                   public CefDisplayHandler,
                   public CefRenderHandler {
 public:
  explicit HostClient(int64_t tab_id) : tab_id_(tab_id) {}

  CefRefPtr<CefLifeSpanHandler> GetLifeSpanHandler() override { return this; }
  CefRefPtr<CefLoadHandler> GetLoadHandler() override { return this; }
  CefRefPtr<CefDisplayHandler> GetDisplayHandler() override { return this; }
  CefRefPtr<CefRenderHandler> GetRenderHandler() override { return this; }

  // CefLifeSpanHandler. DoClose keeps the default (false): with windowless
  // rendering there is no window, so CEF destroys the browser immediately.
  bool OnProcessMessageReceived(CefRefPtr<CefBrowser> browser,
                                CefRefPtr<CefFrame> frame,
                                CefProcessId source_process,
                                CefRefPtr<CefProcessMessage> message) override {
    CEF_REQUIRE_UI_THREAD();
    return g_router_browser && g_router_browser->OnProcessMessageReceived(browser, frame, source_process, message);
  }
  void OnBeforeClose(CefRefPtr<CefBrowser> browser) override {
    CEF_REQUIRE_UI_THREAD();
    if (g_router_browser) {
      g_router_browser->OnBeforeClose(browser);
    }
    TabEntry* entry = g_state->Find(tab_id_);
    if (entry != nullptr) {
      uint64_t request = entry->close_request;
      g_state->Remove(tab_id_);
      if (request != 0) {
        Answer answer(request, "closed");
        answer.Emit();
      }
    }
    if (g_state->shutting_down) {
      g_state->CheckShutdown();
    }
  }

  // CefLoadHandler.
  void OnLoadStart(CefRefPtr<CefBrowser> browser, CefRefPtr<CefFrame> frame, TransitionType transition_type) override {
    CEF_REQUIRE_UI_THREAD();
    if (frame->IsMain()) {
      g_state->OnLoadStart(tab_id_);
    }
  }
  void OnLoadEnd(CefRefPtr<CefBrowser> browser, CefRefPtr<CefFrame> frame, int http_status_code) override {
    CEF_REQUIRE_UI_THREAD();
    if (frame->IsMain()) {
      g_state->OnLoadEnd(tab_id_, http_status_code);
    }
  }
  void OnLoadError(CefRefPtr<CefBrowser> browser,
                   CefRefPtr<CefFrame> frame,
                   ErrorCode error_code,
                   const CefString& error_text,
                   const CefString& failed_url) override {
    CEF_REQUIRE_UI_THREAD();
    if (frame->IsMain()) {
      g_state->OnLoadError(tab_id_, static_cast<int>(error_code));
    }
  }

  // CefDisplayHandler.
  void OnTitleChange(CefRefPtr<CefBrowser> browser, const CefString& title) override {
    CEF_REQUIRE_UI_THREAD();
    TabEntry* entry = g_state->Find(tab_id_);
    if (entry != nullptr) {
      entry->title = title.ToString();
    }
  }

  // CefRenderHandler: windowless surface. Pixels are ignored on purpose.
  void GetViewRect(CefRefPtr<CefBrowser> browser, CefRect& rect) override {
    rect = CefRect(0, 0, 1280, 800);
  }
  bool GetScreenInfo(CefRefPtr<CefBrowser> browser, CefScreenInfo& screen_info) override {
    screen_info.rect = CefRect(0, 0, 1280, 800);
    screen_info.device_scale_factor = 1.0f;
    return true;
  }
  bool GetScreenPoint(CefRefPtr<CefBrowser> browser, int viewX, int viewY, int& screenX, int& screenY) override {
    screenX = viewX;
    screenY = viewY;
    return true;
  }
  void OnPopupShow(CefRefPtr<CefBrowser> browser, bool show) override {}
  void OnPopupSize(CefRefPtr<CefBrowser> browser, const CefRect& rect) override {}
  void OnPaint(CefRefPtr<CefBrowser> browser,
               PaintElementType type,
               const RectList& dirty_rects,
               const void* buffer,
               int width,
               int height) override {
    // Deliberately does not read or log the pixel buffer; only count frames.
    g_paint_count.fetch_add(1, std::memory_order_relaxed);
  }

 private:
  int64_t tab_id_;
  IMPLEMENT_REFCOUNTING(HostClient);
};

// ---------------------------------------------------------------------------
// JS bridge: CefMessageRouter (browser side) + CefMessageRouterRendererSide.
//
// Read Text and Act need a value back from the page. CEF's ExecuteJavaScript
// has no result callback in this version, so the host injects the message
// router's `cefQuery` into each context (renderer side) and runs small scripts
// that report element existence and text through it. The browser side turns
// that report into the protocol answer: real page semantics, no optimistic
// answer.
// ---------------------------------------------------------------------------

bool GetInt64(const CefRefPtr<CefDictionaryValue>& dict, const char* key, int64_t& out);

struct PendingJs {
  int64_t tab = 0;
  std::string selector;
};

std::map<uint64_t, PendingJs> g_pending_js;

void RunJsQuery(uint64_t id, int64_t tab, const std::string& selector, const std::string& kind, const std::string& text) {
  TabEntry* entry = g_state->Find(tab);
  if (entry == nullptr) {
    ErrUnknownTab(id, tab);
    return;
  }
  PendingJs pending;
  pending.tab = tab;
  pending.selector = selector;
  g_pending_js[id] = pending;

  std::string js = "(function(){var e=document.querySelector(" + JsonQuote(selector) + ");var r={req:" + std::to_string(id) + ",kind:" + JsonQuote(kind) + ",found:!!e";
  if (kind == "text") {
    js += ",value:e?e.textContent:''};";
  } else if (kind == "fill") {
    js += "};if(e){e.value=" + JsonQuote(text) + ";";
    js += "e.dispatchEvent(new Event('input',{bubbles:true}));";
    js += "e.dispatchEvent(new Event('change',{bubbles:true}));}";
  } else {
    js += "};if(e){e.click();}";
  }
  js += "window.cefQuery({request:JSON.stringify(r)});})()";
  entry->browser->GetMainFrame()->ExecuteJavaScript(CefString(js), CefString(""), 0);
}

void OnJsQueryResult(const std::string& request) {
  CefRefPtr<CefValue> root = CefParseJSON(CefString(request), JSON_PARSER_RFC);
  if (!root || root->GetType() != VTYPE_DICTIONARY) {
    return;
  }
  CefRefPtr<CefDictionaryValue> dict = root->GetDictionary();
  int64_t req = 0;
  if (!GetInt64(dict, "req", req)) {
    return;
  }
  uint64_t id = static_cast<uint64_t>(req);
  auto it = g_pending_js.find(id);
  if (it == g_pending_js.end()) {
    return;
  }
  PendingJs pending = it->second;
  g_pending_js.erase(it);
  if (g_state->Find(pending.tab) == nullptr) {
    ErrUnknownTab(id, pending.tab);
    return;
  }
  bool found = dict->HasKey("found") && dict->GetType("found") == VTYPE_BOOL && dict->GetBool("found");
  std::string kind = dict->GetString("kind").ToString();
  if (kind == "text") {
    Answer answer(id, "read");
    if (!found) {
      answer.result->SetString("outcome", "Missing");
    } else {
      CefRefPtr<CefDictionaryValue> outcome = CefDictionaryValue::Create();
      outcome->SetString("Text", dict->GetString("value").ToString());
      answer.result->SetDictionary("outcome", outcome);
    }
    answer.Emit();
  } else if (kind == "fill" || kind == "click") {
    Answer answer(id, "acted");
    if (!found) {
      answer.result->SetString("outcome", "Missing");
    } else {
      CefRefPtr<CefDictionaryValue> outcome = CefDictionaryValue::Create();
      CefRefPtr<CefDictionaryValue> inner = CefDictionaryValue::Create();
      inner->SetString("selector", pending.selector);
      outcome->SetDictionary(kind == "fill" ? "Filled" : "Clicked", inner);
      answer.result->SetDictionary("outcome", outcome);
    }
    answer.Emit();
  } else {
    ErrMalformed(id, "unknown JS query result");
  }
}

class JsQueryHandler : public CefMessageRouterBrowserSide::Handler {
 public:
  bool OnQuery(CefRefPtr<CefBrowser> browser,
               CefRefPtr<CefFrame> frame,
               int64_t query_id,
               const CefString& request,
               bool persistent,
               CefRefPtr<Callback> callback) override {
    OnJsQueryResult(request.ToString());
    callback->Success(CefString());
    return true;
  }
};

// ---------------------------------------------------------------------------
// Request dispatch (UI thread).
// ---------------------------------------------------------------------------

uint64_t ParseId(const CefRefPtr<CefDictionaryValue>& request) {
  if (!request->HasKey("id")) {
    return 0;
  }
  if (request->GetType("id") == VTYPE_INT) {
    return static_cast<uint64_t>(request->GetInt("id"));
  }
  if (request->GetType("id") == VTYPE_DOUBLE) {
    return static_cast<uint64_t>(request->GetDouble("id"));
  }
  return 0;
}

bool GetInt64(const CefRefPtr<CefDictionaryValue>& dict, const char* key, int64_t& out) {
  if (!dict->HasKey(key)) {
    return false;
  }
  if (dict->GetType(key) == VTYPE_INT) {
    out = dict->GetInt(key);
    return true;
  }
  if (dict->GetType(key) == VTYPE_DOUBLE) {
    out = static_cast<int64_t>(dict->GetDouble(key));
    return true;
  }
  return false;
}

void HandleHello(uint64_t id, const CefRefPtr<CefDictionaryValue>& request) {
  int64_t protocol = 0;
  if (!GetInt64(request, "protocol", protocol)) {
    ErrMalformed(id, "hello needs an integer protocol");
    return;
  }
  // Always answer this build's version; the client refuses a mismatch.
  Answer answer(id, "hello");
  answer.result->SetInt("protocol", static_cast<int>(kProtocolVersion));
  answer.result->SetString("name", kHostName);
  answer.Emit();
}

void HandleOpenTab(uint64_t id, const CefRefPtr<CefDictionaryValue>& request) {
  std::string url = "about:blank";
  if (request->HasKey("url") && request->GetType("url") == VTYPE_STRING) {
    url = request->GetString("url").ToString();
  }
  CefWindowInfo window_info;
  window_info.SetAsWindowless(0);
  CefBrowserSettings browser_settings;
  browser_settings.windowless_frame_rate = 30;

  // The id is assigned before creation so the client can be wired to it.
  int64_t tab_id = g_state->next_tab;
  CefRefPtr<HostClient> client = new HostClient(tab_id);
  CefRefPtr<CefBrowser> browser = CefBrowserHost::CreateBrowserSync(
      window_info, client, CefString(url), browser_settings, nullptr, nullptr);
  if (!browser) {
    ErrUnavailable(id, "CEF did not create the browser");
    return;
  }
  // The windowless view exists as soon as the browser does; tell CEF its size
  // and that it is visible so offscreen frames are actually produced.
  browser->GetHost()->WasResized();
  browser->GetHost()->WasHidden(false);
  browser->GetHost()->SetWindowlessFrameRate(30);
  CefString actual = browser->GetMainFrame() ? browser->GetMainFrame()->GetURL() : CefString(url);
  g_state->Add(browser);
  Answer answer(id, "opened");
  CefRefPtr<CefDictionaryValue> summary = CefDictionaryValue::Create();
  summary->SetInt("tab", static_cast<int>(tab_id));
  summary->SetString("url", actual.ToString());
  answer.result->SetDictionary("tab", summary);
  answer.Emit();
}

CefRefPtr<CefDictionaryValue> Summary(TabEntry& entry) {
  CefRefPtr<CefDictionaryValue> summary = CefDictionaryValue::Create();
  summary->SetInt("tab", static_cast<int>(entry.id));
  CefString url = entry.browser->GetMainFrame() ? entry.browser->GetMainFrame()->GetURL() : CefString("");
  summary->SetString("url", url.ToString());
  return summary;
}

void HandleAttachTab(uint64_t id, int64_t tab) {
  TabEntry* entry = g_state->Find(tab);
  if (entry == nullptr) {
    ErrUnknownTab(id, tab);
    return;
  }
  Answer answer(id, "attached");
  answer.result->SetDictionary("tab", Summary(*entry));
  answer.Emit();
}

void HandleTabs(uint64_t id) {
  Answer answer(id, "tabs");
  CefRefPtr<CefListValue> list = CefListValue::Create();
  int index = 0;
  for (auto& pair : g_state->tabs) {
    list->SetDictionary(index++, Summary(pair.second));
  }
  answer.result->SetList("tabs", list);
  answer.Emit();
}

void HandleCloseTab(uint64_t id, int64_t tab) {
  TabEntry* entry = g_state->Find(tab);
  if (entry == nullptr) {
    ErrUnknownTab(id, tab);
    return;
  }
  entry->closing = true;
  entry->close_request = id;
  entry->browser->GetHost()->CloseBrowser(true);
}

void HandleNavigate(uint64_t id, int64_t tab, const std::string& url) {
  TabEntry* entry = g_state->Find(tab);
  if (entry == nullptr) {
    ErrUnknownTab(id, tab);
    return;
  }
  if (entry->navigate_request != 0) {
    ErrMalformed(id, "a navigation is already pending on this tab");
    return;
  }
  entry->navigate_request = id;
  entry->navigate_target = url;
  entry->navigate_started = false;
  entry->loaded = false;
  entry->browser->GetMainFrame()->LoadURL(CefString(url));
}

void HandleRead(uint64_t id, int64_t tab, const CefRefPtr<CefValue>& query) {
  TabEntry* entry = g_state->Find(tab);
  if (entry == nullptr) {
    ErrUnknownTab(id, tab);
    return;
  }
  if (!entry->loaded) {
    ErrUnavailable(id, "the tab has no loaded document");
    return;
  }
  CefRefPtr<CefFrame> main_frame = entry->browser->GetMainFrame();
  if (query->GetType() == VTYPE_STRING) {
    std::string kind = query->GetString().ToString();
    if (kind == "Url") {
      Answer answer(id, "read");
      CefRefPtr<CefDictionaryValue> outcome = CefDictionaryValue::Create();
      outcome->SetString("Url", main_frame->GetURL().ToString());
      answer.result->SetDictionary("outcome", outcome);
      answer.Emit();
      return;
    }
    if (kind == "Title") {
      Answer answer(id, "read");
      CefRefPtr<CefDictionaryValue> outcome = CefDictionaryValue::Create();
      outcome->SetString("Title", entry->title);
      answer.result->SetDictionary("outcome", outcome);
      answer.Emit();
      return;
    }
    ErrMalformed(id, "unknown read query");
    return;
  }
  if (query->GetType() == VTYPE_DICTIONARY) {
    CefRefPtr<CefDictionaryValue> dict = query->GetDictionary();
    if (dict->HasKey("Text") && dict->GetType("Text") == VTYPE_DICTIONARY) {
      CefRefPtr<CefDictionaryValue> inner = dict->GetDictionary("Text");
      std::string selector = inner->GetString("selector").ToString();
      if (selector.empty()) {
        selector = "body";
      }
      RunJsQuery(id, tab, selector, "text", "");
      return;
    }
  }
  ErrMalformed(id, "unknown read query shape");
}

void HandleAct(uint64_t id, int64_t tab, const CefRefPtr<CefValue>& action) {
  TabEntry* entry = g_state->Find(tab);
  if (entry == nullptr) {
    ErrUnknownTab(id, tab);
    return;
  }
  if (!entry->loaded) {
    ErrUnavailable(id, "the tab has no loaded document");
    return;
  }
  if (action->GetType() != VTYPE_DICTIONARY) {
    ErrMalformed(id, "action must be an object");
    return;
  }
  CefRefPtr<CefDictionaryValue> dict = action->GetDictionary();
  std::string selector;
  bool fill = false;
  std::string text;
  if (dict->HasKey("Click") && dict->GetType("Click") == VTYPE_DICTIONARY) {
    selector = dict->GetDictionary("Click")->GetString("selector").ToString();
  } else if (dict->HasKey("Fill") && dict->GetType("Fill") == VTYPE_DICTIONARY) {
    CefRefPtr<CefDictionaryValue> inner = dict->GetDictionary("Fill");
    selector = inner->GetString("selector").ToString();
    text = inner->GetString("text").ToString();
    fill = true;
  } else {
    ErrMalformed(id, "unknown action shape");
    return;
  }
  if (selector.empty()) {
    ErrMalformed(id, "act selector is empty");
    return;
  }
  RunJsQuery(id, tab, selector, fill ? "fill" : "click", text);
}

void HandleAxSnapshot(uint64_t id, int64_t tab) {
  if (g_state->Find(tab) == nullptr) {
    ErrUnknownTab(id, tab);
    return;
  }
  ErrUnsupported(id, "ax_snapshot (no CefAccessibilityHandler is wired in this spike)");
}

void HandleLine(const std::string& line) {
  CefRefPtr<CefValue> root = CefParseJSON(CefString(line), JSON_PARSER_RFC);
  if (!root || root->GetType() != VTYPE_DICTIONARY) {
    ErrMalformed(0, "request is not a JSON object");
    return;
  }
  CefRefPtr<CefDictionaryValue> request = root->GetDictionary();
  uint64_t id = ParseId(request);

  // The Rust boundary nests the tagged enum: {"id":N,"op":{"op":"hello",...}}.
  // A flat {"id":N,"op":"hello",...} is also accepted for manual probing.
  CefRefPtr<CefDictionaryValue> fields = request;
  std::string op;
  if (request->HasKey("op") && request->GetType("op") == VTYPE_STRING) {
    op = request->GetString("op").ToString();
  } else if (request->HasKey("op") && request->GetType("op") == VTYPE_DICTIONARY) {
    fields = request->GetDictionary("op");
    if (fields->HasKey("op") && fields->GetType("op") == VTYPE_STRING) {
      op = fields->GetString("op").ToString();
    }
  }
  if (op.empty()) {
    ErrMalformed(id, "request has no op string");
    return;
  }
  if (op == "hello") {
    HandleHello(id, fields);
    return;
  }
  if (op == "open_tab") {
    HandleOpenTab(id, fields);
    return;
  }
  if (op == "tabs") {
    HandleTabs(id);
    return;
  }
  if (op == "shutdown") {
    Answer answer(id, "shutdown");
    answer.Emit();
    g_state->BeginShutdown();
    return;
  }
  int64_t tab = 0;
  if (!GetInt64(fields, "tab", tab)) {
    ErrMalformed(id, op + " needs an integer tab");
    return;
  }
  if (op == "attach_tab") {
    HandleAttachTab(id, tab);
    return;
  }
  if (op == "close_tab") {
    HandleCloseTab(id, tab);
    return;
  }
  if (op == "navigate") {
    if (fields->GetType("url") != VTYPE_STRING) {
      ErrMalformed(id, "navigate needs a url string");
      return;
    }
    HandleNavigate(id, tab, fields->GetString("url").ToString());
    return;
  }
  if (op == "read") {
    if (!fields->HasKey("query")) {
      ErrMalformed(id, "read needs a query");
      return;
    }
    HandleRead(id, tab, fields->GetValue("query"));
    return;
  }
  if (op == "act") {
    if (!fields->HasKey("action")) {
      ErrMalformed(id, "act needs an action");
      return;
    }
    HandleAct(id, tab, fields->GetValue("action"));
    return;
  }
  if (op == "ax_snapshot") {
    HandleAxSnapshot(id, tab);
    return;
  }
  ErrMalformed(id, "unknown op '" + op + "'");
}

// ---------------------------------------------------------------------------
// Tasks: stdin reading happens off-thread, every CEF call runs on the UI thread.
// ---------------------------------------------------------------------------

class LineTask : public CefTask {
 public:
  explicit LineTask(std::string line) : line_(std::move(line)) {}
  void Execute() override { HandleLine(line_); }

 private:
  std::string line_;
  IMPLEMENT_REFCOUNTING(LineTask);
};

class EofTask : public CefTask {
 public:
  void Execute() override {
    if (!g_state->shutting_down) {
      std::fputs("cef-host: stdin closed, shutting down\n", stderr);
      g_state->BeginShutdown();
    }
  }
  IMPLEMENT_REFCOUNTING(EofTask);
};

void StdinLoop() {
  std::string line;
  while (std::getline(std::cin, line)) {
    if (!line.empty() && line.back() == '\r') {
      line.pop_back();
    }
    if (line.empty()) {
      continue;
    }
    CefPostTask(TID_UI, new LineTask(line));
  }
  CefPostTask(TID_UI, new EofTask());
}

CefRefPtr<CefMessageRouterRendererSide> g_router_renderer;
JsQueryHandler* g_query_handler = nullptr;

class HostApp : public CefApp, public CefBrowserProcessHandler, public CefRenderProcessHandler {
 public:
  CefRefPtr<CefBrowserProcessHandler> GetBrowserProcessHandler() override { return this; }
  CefRefPtr<CefRenderProcessHandler> GetRenderProcessHandler() override { return this; }

  // Browser process: one router for the life of the host.
  void OnContextInitialized() override {
    CefMessageRouterConfig config;
    g_router_browser = CefMessageRouterBrowserSide::Create(config);
    g_query_handler = new JsQueryHandler();
    g_router_browser->AddHandler(g_query_handler, true);
  }

  // Render process: inject cefQuery/cefQueryCancel into every context.
  void OnContextCreated(CefRefPtr<CefBrowser> browser, CefRefPtr<CefFrame> frame, CefRefPtr<CefV8Context> context) override {
    if (!g_router_renderer) {
      CefMessageRouterConfig config;
      g_router_renderer = CefMessageRouterRendererSide::Create(config);
    }
    g_router_renderer->OnContextCreated(browser, frame, context);
  }
  void OnContextReleased(CefRefPtr<CefBrowser> browser, CefRefPtr<CefFrame> frame, CefRefPtr<CefV8Context> context) override {
    if (g_router_renderer) {
      g_router_renderer->OnContextReleased(browser, frame, context);
    }
  }
  bool OnProcessMessageReceived(CefRefPtr<CefBrowser> browser,
                                CefRefPtr<CefFrame> frame,
                                CefProcessId source_process,
                                CefRefPtr<CefProcessMessage> message) override {
    return g_router_renderer && g_router_renderer->OnProcessMessageReceived(browser, frame, source_process, message);
  }

  IMPLEMENT_REFCOUNTING(HostApp);
};

// ---------------------------------------------------------------------------
// Entry point.
// ---------------------------------------------------------------------------

std::string ArgValue(int argc, char* argv[], const std::string& name, const std::string& fallback) {
  for (int i = 1; i < argc; ++i) {
    std::string arg = argv[i];
    std::string prefix = "--" + name + "=";
    if (arg.rfind(prefix, 0) == 0) {
      return arg.substr(prefix.size());
    }
  }
  return fallback;
}

}  // namespace

int main(int argc, char* argv[]) {
  CefMainArgs main_args(argc, argv);
  // The same app object is used by the browser process and by the render
  // subprocess (which needs the message-router renderer side).
  CefRefPtr<HostApp> app = new HostApp();

  // Render/GPU/utility subprocesses run the same binary; they exit here.
  int exit_code = CefExecuteProcess(main_args, app, nullptr);
  if (exit_code >= 0) {
    return exit_code;
  }

  std::string resources = ArgValue(argc, argv, "cef-resources", "");
  std::string locales = ArgValue(argc, argv, "cef-locales", "");
  std::string cache = ArgValue(argc, argv, "cef-cache", "");
  std::string log_file = ArgValue(argc, argv, "cef-log", "");
  std::string log_level = ArgValue(argc, argv, "cef-log-level", "warning");

  CefSettings settings;
  settings.no_sandbox = true;
  settings.windowless_rendering_enabled = true;
  settings.multi_threaded_message_loop = false;
  settings.external_message_pump = false;
  settings.log_severity = LOGSEVERITY_WARNING;
  if (log_level == "info") {
    settings.log_severity = LOGSEVERITY_INFO;
  } else if (log_level == "verbose") {
    settings.log_severity = LOGSEVERITY_VERBOSE;
  } else if (log_level == "error") {
    settings.log_severity = LOGSEVERITY_ERROR;
  }
  settings.background_color = 0xFFFFFFFF;
  if (!resources.empty()) {
    CefString(&settings.resources_dir_path) = resources;
  }
  if (!locales.empty()) {
    CefString(&settings.locales_dir_path) = locales;
  }
  if (!cache.empty()) {
    // cache_path must live under root_cache_path (CEF validates it).
    CefString(&settings.root_cache_path) = cache;
    CefString(&settings.cache_path) = cache + "/profile";
  }
  if (!log_file.empty()) {
    CefString(&settings.log_file) = log_file;
  }

  std::fprintf(stderr,
               "cef-host: version %s resources=%s locales=%s cache=%s\n",
               CEF_VERSION,
               CefString(&settings.resources_dir_path).ToString().c_str(),
               CefString(&settings.locales_dir_path).ToString().c_str(),
               CefString(&settings.cache_path).ToString().c_str());
  if (!CefInitialize(main_args, settings, app.get(), nullptr)) {
    std::fputs("cef-host: CefInitialize failed\n", stderr);
    return CefGetExitCode() == 0 ? 1 : CefGetExitCode();
  }

  HostState state;
  g_state = &state;
  std::thread stdin_thread(StdinLoop);
  stdin_thread.detach();

  CefRunMessageLoop();
  // The router must be destroyed on its creating thread before CefShutdown;
  // its handler does not outlive it.
  if (g_router_browser && g_query_handler) {
    g_router_browser->RemoveHandler(g_query_handler);
  }
  delete g_query_handler;
  g_query_handler = nullptr;
  g_router_browser = nullptr;
  std::fprintf(stderr, "cef-host: offscreen paints=%llu\n",
               static_cast<unsigned long long>(g_paint_count.load()));
  CefShutdown();
  return 0;
}
