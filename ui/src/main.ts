// Rowser P0 static shell router. Hash routes only: it toggles `hidden` and `aria-current` and moves
// focus to the active view heading. `#main` is the skip link: it keeps the current view and focuses
// the main landmark instead of routing to Handoff. No storage, no network, no timers, no rendered
// text: the copy is static HTML.
import "./tokens.css"
import "./shell.css"

const VIEWS = ["handoff", "hunts", "vault", "settings"] as const
type View = (typeof VIEWS)[number]

const isView = (id: string): id is View => (VIEWS as readonly string[]).includes(id)

function render(moveFocus: boolean): void {
  const id = location.hash.slice(1)
  if (id === "main") {
    if (moveFocus) document.getElementById("main")?.focus({ preventScroll: true })
    return
  }
  const active: View = isView(id) ? id : "handoff"
  for (const view of VIEWS) {
    const section = document.getElementById(view)
    if (section) section.hidden = view !== active
    const link = document.querySelector<HTMLAnchorElement>(`nav a[href="#${view}"]`)
    if (link) {
      if (view === active) link.setAttribute("aria-current", "page")
      else link.removeAttribute("aria-current")
    }
  }
  if (moveFocus) document.getElementById(`${active}-title`)?.focus({ preventScroll: true })
}

render(false)
addEventListener("hashchange", () => render(true))
