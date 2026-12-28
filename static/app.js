// The only script of the site: suggestions while typing in a text field. The site
// must stay usable without it.
//
// It applies to fields that have a "data-complete" attribute, which says what to
// suggest. The suggestions themselves come from the server: see complete.ml.
"use strict";

let count = 0; // to give each list a different id

function complete(input) {
  const list = document.createElement("ul");
  list.id = "suggestions-" + count++;
  list.hidden = true;
  list.setAttribute("role", "listbox");
  input.after(list);
  // For screen readers. See https://www.w3.org/WAI/ARIA/apg/patterns/combobox/
  input.setAttribute("role", "combobox");
  input.setAttribute("aria-autocomplete", "list");
  input.setAttribute("aria-controls", list.id);
  input.setAttribute("aria-expanded", "false");

  let items = []; // what is shown: [what to write, explanation]
  let chosen = -1; // the item chosen with the arrows, or -1
  let start = 0, end = 0; // the part of the text to replace
  let request = null; // the one being waited for

  function close() {
    if (request) request.abort();
    request = null;
    list.hidden = true;
    items = [];
    chosen = -1;
    input.setAttribute("aria-expanded", "false");
    input.removeAttribute("aria-activedescendant");
  }

  function choose(n) {
    chosen = n;
    [...list.children].forEach((li, i) => li.setAttribute("aria-selected", i === n));
    input.setAttribute("aria-activedescendant", list.children[n].id);
    list.children[n].scrollIntoView({ block: "nearest" });
  }

  function show() {
    list.replaceChildren(...items.map(([name, explanation], i) => {
      const li = document.createElement("li");
      const span = document.createElement("span");
      li.id = list.id + "-" + i;
      li.setAttribute("role", "option");
      li.setAttribute("aria-selected", "false");
      // textContent, never innerHTML: titles are written by users.
      li.textContent = name;
      span.textContent = explanation;
      li.append(span);
      // Not "click": the field would lose the focus first, which closes the list.
      li.addEventListener("mousedown", event => {
        event.preventDefault();
        accept(i);
      });
      return li;
    }));
    list.hidden = false;
    input.setAttribute("aria-expanded", "true");
  }

  // Asks for suggestions for the word before the cursor. If there is no word yet,
  // only when [force] is true.
  async function open(force) {
    close();
    const cursor = input.selectionStart;
    const before = input.value.slice(0, cursor);
    const wordStart = Math.max(before.lastIndexOf(" "), before.lastIndexOf("(")) + 1;
    const word = before.slice(wordStart);
    if (!word && !force) return;
    const mine = request = new AbortController();
    try {
      const query = new URLSearchParams({ kind: input.dataset.complete, word });
      const response = await fetch("/complete?" + query, { signal: mine.signal });
      if (!response.ok) return;
      const answer = await response.json();
      if (request !== mine) return; // something else was typed since
      start = wordStart + answer.start;
      end = cursor;
      items = answer.items.filter(([name]) => name !== input.value.slice(start, end));
      if (items.length > 0) show();
    } catch (error) {
      // Not worth telling: the field works without suggestions.
      if (error.name !== "AbortError") console.warn("no suggestions:", error);
    }
  }

  function accept(n) {
    const name = items[n][0];
    const isCondition = name.endsWith(":"); // a value must follow, like under:movies
    const text = isCondition ? name : name + " ";
    const after = input.value.slice(end).replace(/^ /, "");
    input.value = input.value.slice(0, start) + text + after;
    input.setSelectionRange(start + text.length, start + text.length);
    input.dispatchEvent(new Event("change", { bubbles: true }));
    if (isCondition) open(true); else close();
  }

  input.addEventListener("input", () => open(false));
  input.addEventListener("blur", close);
  input.addEventListener("keydown", event => {
    if (event.isComposing) return; // typing an accent, for example
    const n = items.length;
    if (list.hidden) {
      if (event.key !== "ArrowDown") return;
      open(true);
    }
    else if (event.key === "ArrowDown") choose((chosen + 1) % n);
    else if (event.key === "ArrowUp") choose((Math.max(chosen, 0) + n - 1) % n);
    else if (event.key === "Escape") close();
    else if (event.key === "Tab" && !event.shiftKey) accept(Math.max(chosen, 0));
    else if (event.key === "Enter" && chosen >= 0) accept(chosen);
    else return;
    event.preventDefault();
  });
}

document.querySelectorAll("[data-complete]").forEach(complete);

// Listing people also chooses the option "Its owner and".
const people = document.getElementById("people");
if (people)
  for (const event of ["input", "change"])
    people.addEventListener(event, () => {
      if (people.value.trim())
        document.querySelector("input[name=see][value=people]").checked = true;
    });
