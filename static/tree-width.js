// Changes the width of the pane with the mouse, and remembers it. Pages without a tree
// also depend on it, to have the rest at the same place.
// This runs before the page is displayed, so that nothing moves.
{
  const name = "tree-width"
  const setWidth = width => document.body.style.setProperty(`--${name}`, width)
  setWidth(localStorage.getItem(name) ?? "")

  const side = document.querySelector("#side")
  // enough for the longest title
  const maxWidth = () => {
    side.style.width = "max-content"
    const width = Math.ceil(side.getBoundingClientRect().width)
    side.style.width = ""
    return Math.max(width, side.offsetWidth)
  }

  if (document.querySelector("#tree")) {
    // The line on its right. A double click restores the first width.
    const line = document.createElement("div")
    line.id = "resizer"
    line.title = "Drag to resize"
    line.addEventListener("pointerdown", event => {
      event.preventDefault() // selects no text
      line.setPointerCapture(event.pointerId)
      const start = side.offsetWidth - event.clientX
      const max = maxWidth()
      line.onpointermove = event => setWidth(`${Math.min(start + event.clientX, max)}px`)
    })
    line.addEventListener("lostpointercapture", () => {
      line.onpointermove = null
      localStorage.setItem(name, `${side.offsetWidth}px`)
    })
    line.addEventListener("dblclick", () => {
      setWidth("")
      localStorage.removeItem(name)
    })
    side.append(line)
  }
}
