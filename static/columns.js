// Changes the width of the tree and of the page with the mouse, and remembers it.
// This runs before the page is displayed, so that nothing moves.
{
  const setWidth = (name, width) => document.body.style.setProperty(`--${name}`, width)
  for (const name of ["tree-width", "page-width"]) {
    setWidth(name, localStorage.getItem(name) ?? "")
  }

  // The line on the right of a column. A double click restores the first width.
  const resizer = (name, column, maxWidth) => {
    const line = document.createElement("div")
    line.className = "resizer"
    line.title = "Drag to resize"
    line.addEventListener("pointerdown", event => {
      event.preventDefault() // selects no text
      line.setPointerCapture(event.pointerId)
      const start = column.offsetWidth - event.clientX
      const max = Math.max(maxWidth(), column.offsetWidth)
      line.onpointermove = event => {
        setWidth(name, `${Math.min(start + event.clientX, max)}px`)
      }
    })
    line.addEventListener("lostpointercapture", () => {
      line.onpointermove = null
      localStorage.setItem(name, `${column.offsetWidth}px`)
    })
    line.addEventListener("dblclick", () => {
      setWidth(name, "")
      localStorage.removeItem(name)
    })
    return line
  }

  const tree = document.querySelector("#tree")
  // enough for the longest title
  const treeContent = () => {
    tree.style.width = "max-content"
    const width = Math.ceil(tree.getBoundingClientRect().width)
    tree.style.width = ""
    return width
  }
  if (tree) tree.after(resizer("tree-width", tree, treeContent))

  // the style stops it where the header needs the room
  addEventListener("DOMContentLoaded", () => {
    const page = document.querySelector("#page")
    page.after(resizer("page-width", page, () => Infinity))
  })
}
