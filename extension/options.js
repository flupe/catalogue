const input = document.querySelector("#catalogue")
const saved = document.querySelector("#saved")

chrome.storage.local.get("catalogue").then(({ catalogue = "" }) => input.value = catalogue)

document.querySelector("form").addEventListener("submit", async event => {
  event.preventDefault()
  // only the site, if it's the address of one of its pages
  input.value = new URL("/", input.value).href
  await chrome.storage.local.set({ catalogue: input.value })
  saved.textContent = "Saved. The button now adds the current page there."
})

input.addEventListener("input", () => saved.textContent = "")
