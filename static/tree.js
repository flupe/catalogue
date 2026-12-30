// remember which folders of the tree are open, and how far the tree was scrolled.
// this runs before the first frame, so nothing jumps
{
  const KEY = "open-folders"
  const tree = $("#tree")

  const opened = JSON.parse(localStorage.getItem(KEY) ?? "{}") // by path
  const save   = () => localStorage.setItem(KEY, JSON.stringify(opened))

  for (const folder of tree.$$("details")) {
    const path = folder.dataset.path

    // those on the way to the current page are always open, and stay open afterwards
    if ("onPath" in folder.dataset) opened[path] = true
    else folder.open = opened[path] ?? folder.open

    folder.$("summary").on("click", () => {
      opened[path] = !folder.open // it hasn't changed yet
      save()
    })
  }

  save()

  tree.scrollTop = sessionStorage.getItem("tree-scroll") ?? 0
  on("pagehide", () => sessionStorage.setItem("tree-scroll", tree.scrollTop))

  // if the current position is out of sight
  const current = tree.$("[aria-current]")?.getBoundingClientRect()
  const visible = tree.getBoundingClientRect()

  // we scroll to put it into view
  if (current?.top    < visible.top   ) tree.scrollTop -= visible.top - current.top
  if (current?.bottom > visible.bottom) tree.scrollTop += current.bottom - visible.bottom
}
