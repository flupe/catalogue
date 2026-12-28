// The button opens the form of the catalogue in a new tab, already filled with the
// address and title of the current one. Nothing else is ever read or sent.
chrome.action.onClicked.addListener(async tab => {
  const { catalogue } = await chrome.storage.local.get("catalogue")
  if (!catalogue) return chrome.runtime.openOptionsPage()

  const form = new URL("add", catalogue)
  // not the pages of the browser itself, like its settings
  if (/^https?:/.test(tab.url)) {
    form.searchParams.set("url", tab.url)
    form.searchParams.set("title", tab.title)
  }
  chrome.tabs.create({ url: form.href, index: tab.index + 1, openerTabId: tab.id })
})
