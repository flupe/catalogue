// script to set the width of the sidepane using the pointer
// custom width is saved in the local storage
// script runs before the first frame, so nothing jumps
{
  // used for local-storage, and as a CSS variable
  const KEY = "tree-width"

  // the sidebar element
  const side = $("#side")

  // set the CSS width property for the sidebar
  const setWidth = width => document.body.style.setProperty(`--${KEY}`, width)

  // The line resize guide
  const line = document.createElement("div")
  line.id    = "resizer"
  line.title = "Drag to resize"

  let resizing = false
  let start    = 0

  line.on("pointerdown", e => {
    e.preventDefault()
    line.setPointerCapture(e.pointerId)
    resizing = true
    start = side.offsetWidth - e.clientX
  })

  line.on("pointermove", ({ clientX }) => {
    if (resizing) setWidth(`${start + clientX}px`)
  })

  line.on("lostpointercapture", () => {
    resizing = false
    localStorage.setItem(KEY, `${side.offsetWidth}px`)
  })

  // double-clicking on the line removes the custom width
  line.on("dblclick", () => {
    setWidth("")
    localStorage.removeItem(KEY)
  })

  side.append(line)
  setWidth(localStorage.getItem(KEY) ?? "")
}
