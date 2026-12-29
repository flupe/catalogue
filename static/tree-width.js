// Changes the width of the pane with the mouse, and remembers it for all the pages.
// The style keeps it between what its content needs and half of the window.
// This runs before the page is displayed, so that nothing moves.
{
  const name = "tree-width"
  const setWidth = width => document.body.style.setProperty(`--${name}`, width)
  setWidth(localStorage.getItem(name) ?? "")

  const side = document.querySelector("#side")
  // The line on its right. A double click restores the first width.
  const line = document.createElement("div")
  line.id = "resizer"
  line.title = "Drag to resize"
  line.addEventListener("pointerdown", event => {
    event.preventDefault() // selects no text
    line.setPointerCapture(event.pointerId)
    const start = side.offsetWidth - event.clientX
    line.onpointermove = event => setWidth(`${start + event.clientX}px`)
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
