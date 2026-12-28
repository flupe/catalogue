// The only script of the site: suggestions while typing in a text field. The site
// must stay usable without it.
//
// It applies to fields that have a "data-complete" attribute, which says what to
// suggest. What exists is written in the page by the server: see suggestions.rs.
"use strict";

const known = JSON.parse(document.getElementById("suggestions").textContent);

// Each suggestion is [what to write, explanation].
const people = known.people.map(name => [name, {
  "g:public": "everyone", "g:signed-users": "everyone signed in",
}[name] ?? ""]);
const me = known.me ? [["me", known.me]] : [];
const names = known.names.map(({ name, title }) => [name, title]);
const usableTags = known.names.filter(tag => tag.usable).map(({ name, title }) => [name, title]);
const dates = "30d, 6m, 1y, 2026-12-25";
const conditions = [
  ["under:", "anywhere inside a tag or query"],
  ["child:", "directly inside a tag or query"],
  ["kind:", "bookmark, tag or query"],
  ["url:", "domain, with an optional path"],
  ["after:", dates],
  ["before:", dates],
  ["created-by:", "a user"],
  ["owned-by:", "a person or group"],
  ["readable-by:", "a person or group"],
  ["not", ""], ["or", ""], ["and", ""],
];
const values = { // what can follow each condition
  "under": names,
  "child": names,
  "kind": [["bookmark", ""], ["tag", ""], ["query", ""]],
  "created-by": [...me, ...people.filter(([name]) => name.startsWith("u:"))],
  "owned-by": [...me, ...people],
  "readable-by": [...me, ...people],
};

// What starts with [typed] comes first, then what has a word that does.
function matching(typed, items) {
  typed = typed.toLowerCase();
  const starts = ([name]) => name.toLowerCase().startsWith(typed);
  const hasWord = ([name, text]) => {
    const all = (name + " " + text).toLowerCase();
    for (let i = all.indexOf(typed); i >= 0; i = all.indexOf(typed, i + 1))
      if (i === 0 || !/[\p{L}\p{N}]/u.test(all[i - 1])) return true;
    return false;
  };
  const others = items.filter(item => !starts(item) && hasWord(item));
  return [...items.filter(starts), ...others].slice(0, 8);
}

// Suggestions for a word, and where the part to replace starts in it.
function suggest(kind, word) {
  if (kind === "tag") return { start: 0, items: matching(word, usableTags) };
  if (kind === "person") return { start: 0, items: matching(word, people) };
  const colon = word.indexOf(":");
  if (colon < 0) {
    const typed = word.toLowerCase();
    return { start: 0, items: conditions.filter(([name]) => name.startsWith(typed)) };
  }
  const items = values[word.slice(0, colon).toLowerCase()] ?? [];
  return { start: colon + 1, items: matching(word.slice(colon + 1), items) };
}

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

  function close() {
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

  // Suggests something for the word before the cursor. If there is no word yet, only
  // when [force] is true.
  function open(force) {
    close();
    const cursor = input.selectionStart;
    const before = input.value.slice(0, cursor);
    const wordStart = Math.max(before.lastIndexOf(" "), before.lastIndexOf("(")) + 1;
    const word = before.slice(wordStart);
    if (!word && !force) return;
    const suggested = suggest(input.dataset.complete, word);
    start = wordStart + suggested.start;
    end = cursor;
    items = suggested.items.filter(([name]) => name !== input.value.slice(start, end));
    if (items.length > 0) show();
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
const readers = document.getElementById("people");
if (readers)
  for (const event of ["input", "change"])
    readers.addEventListener(event, () => {
      if (readers.value.trim())
        document.querySelector("input[name=see][value=people]").checked = true;
    });
