// Remembers which folders of the tree are open, and how far it was scrolled.
// This runs before the page is displayed, so that nothing moves.
{
  const tree = document.querySelector("#tree")
  const open = JSON.parse(localStorage.getItem("open-folders") ?? "{}") // by path
  const save = () => localStorage.setItem("open-folders", JSON.stringify(open))

  for (const folder of tree.querySelectorAll("details")) {
    const path = folder.dataset.path
    // those on the way to the current page are always open, and stay open afterwards
    if ("onPath" in folder.dataset) open[path] = true
    else folder.open = open[path] ?? folder.open

    folder.querySelector("summary").addEventListener("click", event => {
      if (event.target.closest("a")) return // goes to its page instead
      open[path] = !folder.open // it hasn't changed yet
      save()
    })
  }
  save()

  tree.scrollTop = sessionStorage.getItem("tree-scroll") ?? 0
  addEventListener("pagehide", () => sessionStorage.setItem("tree-scroll", tree.scrollTop))

  // if the current folder is out of sight
  const current = tree.querySelector("[aria-current]")?.getBoundingClientRect()
  const visible = tree.getBoundingClientRect()
  if (current?.top < visible.top) tree.scrollTop -= visible.top - current.top
  if (current?.bottom > visible.bottom) tree.scrollTop += current.bottom - visible.bottom
}
