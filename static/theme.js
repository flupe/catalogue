// Light or dark mode, against the settings of the system. The browser remembers it.
// This runs before the page is displayed, so that the colors don't change.
{
  const root = document.documentElement
  const chosen = localStorage.getItem("theme") // "light", "dark" or null
  if (chosen) root.dataset.theme = chosen

  addEventListener("DOMContentLoaded", () => {
    const choices = document.querySelector("#theme")
    choices.hidden = false // useless without this script
    choices.querySelector(`[value=${chosen ?? "system"}]`).checked = true
    choices.addEventListener("change", ({ target: { value } }) => {
      if (value === "system") {
        delete root.dataset.theme
        localStorage.removeItem("theme")
      } else {
        root.dataset.theme = value
        localStorage.setItem("theme", value)
      }
    })
  })
}
