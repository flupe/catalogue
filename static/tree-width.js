// Changes the width of the tree with the mouse, and remembers it. Pages without a tree
// also depend on it, to have the rest at the same place.
// This runs before the page is displayed, so that nothing moves.
{
  const name = "tree-width"
  const setWidth = width => document.body.style.setProperty(`--${name}`, width)
  setWidth(localStorage.getItem(name) ?? "")

  const tree = document.querySelector("#tree")
  // enough for the longest title
  const maxWidth = () => {
    tree.style.width = "max-content"
    const width = Math.ceil(tree.getBoundingClientRect().width)
    tree.style.width = ""
    return Math.max(width, tree.offsetWidth)
  }

  if (tree) {
    // The line on its right. A double click restores the first width.
    const line = document.createElement("div")
    line.id = "resizer"
    line.title = "Drag to resize"
    line.addEventListener("pointerdown", event => {
      event.preventDefault() // selects no text
      line.setPointerCapture(event.pointerId)
      const start = tree.offsetWidth - event.clientX
      const max = maxWidth()
      line.onpointermove = event => setWidth(`${Math.min(start + event.clientX, max)}px`)
    })
    line.addEventListener("lostpointercapture", () => {
      line.onpointermove = null
      localStorage.setItem(name, `${tree.offsetWidth}px`)
    })
    line.addEventListener("dblclick", () => {
      setWidth("")
      localStorage.removeItem(name)
    })
    tree.after(line)
  }
}
