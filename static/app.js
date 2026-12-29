const $  = document.querySelector.bind(document)
const $$ = document.querySelectorAll.bind(document)

// hacks, for convenience
Element.prototype.$ = function(s) { return this.querySelector(s)    }
Element.prototype.$$ = function(s) { return this.querySelectorAll(s) }
EventTarget.prototype.on = function(...args) { this.addEventListener.apply(this, args) }

// All the data visible to the visitor, used for completion
const known = JSON.parse($("#suggestions").textContent)

// Each suggestion has:
// - kind: also its class in the list, to give it a style
// - text: what to write
// - about: an explanation
// - shown: what to show, if it's not the text
const suggestion = (kind, text, about = "", shown = text) => ({ kind, text, about, shown })

const persons = known.persons.map(name => suggestion("person", name))
const groups  = known.groups.map(name =>
  suggestion("group", name, { public: "everyone", users: "everyone signed in" }[name])
)
const tags    = known.tags.map(tag => suggestion("tag", tag.name, tag.title, tag.full_name))
const queries = known.queries.map(query =>
  suggestion("query", query.name, query.title, query.full_name)
)

// the tags that the visitor can add to things
const usableTags = tags.filter((_, i) => known.tags[i].usable)

// in formulas, whoever is logged in can write "me"
const me = known.me ? [suggestion("person", "me", known.me)] : []

const dates = "30d, 6m, 1y, 2026-12-25"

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
  ["not"], ["or"], ["and"],
].map(([text, about]) => suggestion("condition", text, about))

const values = { // what can follow each condition
  "under": [...tags, ...queries],
  "child": [...tags, ...queries],
  "kind": ["bookmark", "tag", "query"].map(name => suggestion("kind", name)),
  "created-by": [...me, ...persons],
  "owned-by": [...me, ...persons, ...groups],
  "readable-by": [...me, ...persons, ...groups],
}

// What starts with [typed] comes first, then what has a word that does.
function matching(typed, items) {
  typed = typed.toLowerCase();
  const starts = ({ text, shown }) =>
    [text, shown].some(name => name.toLowerCase().startsWith(typed));
  const hasWord = ({ text, about }) => {
    const all = (text + " " + about).toLowerCase();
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
  if (kind === "any-tag") return { start: 0, items: matching(word, tags) };
  if (kind === "person") return { start: 0, items: matching(word, [...persons, ...groups]) };
  const colon = word.indexOf(":");
  if (colon < 0) {
    const typed = word.toLowerCase();
    return { start: 0, items: conditions.filter(({ text }) => text.startsWith(typed)) };
  }
  const items = values[word.slice(0, colon).toLowerCase()] ?? [];
  return { start: colon + 1, items: matching(word.slice(colon + 1), items) };
}

// The HTML of what a suggestion shows. Persons and groups, alone or at the start of a full
// name like public/movies, have the same colors as in the pages: see owner_color in
// pages/mod.rs.
function shownParts({ kind, shown }) {
  const isPerson = kind === "person" || kind === "group"
  const length = isPerson ? shown.length : shown.indexOf("/") + 1
  if (!length) return [shown]
  const name  = shown.slice(0, length)
  const owner = document.createElement("span")
  const color = name === "me" ? "user" : { "~": "user", "@": "group" }[name[0]]
  owner.classList.add("owner", color ?? name.replace("/", ""))
  owner.textContent = name
  return [owner, shown.slice(length)]
}

// increasing count for all autocomplete inputs on the page
let count = 0;

// initialize completion for the given input
function complete(input) {

  // 1. create suggestion list DOM element
  const list = document.createElement("ul")

  list.id     = `suggestions-${count++}`
  list.hidden = true
  list.classList.add('suggestions')
  list.setAttribute("role", "listbox")
  list.setAttribute("aria-label", "Suggestions")

  input.after(list)

  // 2. for screen readers, we set a few accessibility fields
  //    (see https://www.w3.org/WAI/ARIA/apg/patterns/combobox/)
  input.setAttribute("role", "combobox")
  input.setAttribute("aria-autocomplete", "list")
  input.setAttribute("aria-controls", list.id)
  input.setAttribute("aria-expanded", "false")

  const isTags = input.dataset.complete === "tag"

  let items = []         // the suggestions shown
  let chosen = -1        // the item chosen with the arrows, or -1
  let start = 0, end = 0 // the part of the text to replace

  // close the suggestion box
  function close() {
    list.hidden = true
    items = []
    chosen = -1
    input.setAttribute("aria-expanded", "false")
    input.removeAttribute("aria-activedescendant")
  }

  // explicitely select a suggested item
  function choose(n) {
    chosen = n
    for (const li of list.children)
      li.setAttribute("aria-selected", li === list.children[n])
    input.setAttribute("aria-activedescendant", list.children[n].id)
    list.children[n].scrollIntoView({ block: "nearest" })
  }

  // show the suggestion list
  function show() {
    list.hidden = false
    input.setAttribute("aria-expanded", "true")
    list.replaceChildren(...items.map((item, i) => {
      const li     = document.createElement("li");
      const bubble = document.createElement("span");
      const span   = document.createElement("span");

      bubble.classList.toggle('bubble')
      span.classList.toggle('explainer')

      li.classList.add(item.kind)
      li.id = `${list.id}-${i}`
      li.setAttribute("role", "option")
      li.setAttribute("aria-selected", "false")

      // text, never innerHTML: titles are written by users.
      bubble.append(...shownParts(item))
      span.textContent   = item.about

      li.append(bubble)
      li.append(span)

      // not "click": the field would lose the focus first, which closes the list
      li.on("mousedown", event => {
        event.preventDefault()
        accept(i)
      })

      return li
    }))
  }

  // Suggests something for the word before the cursor. If there is no word yet, only
  // when [force] is true.
  function open(force) {
    close();
    const cursor = input.selectionStart;
    const before = input.value.slice(0, cursor);
    // Tags are separated by commas, and the rest by spaces.
    const word = before.match(isTags ? /[^,\s][^,]*$|$/ : /[^ (]*$/)[0];
    const wordStart = cursor - word.length;
    if (!word && !force) return;
    const suggested = suggest(input.dataset.complete, word);
    start = wordStart + suggested.start;
    end = cursor;
    items = suggested.items.filter(({ text }) => text !== input.value.slice(start, end));
    if (items.length > 0) show();
  }

  function accept(n) {
    const isCondition = items[n].text.endsWith(":"); // a value must follow, like under:movies
    const text = items[n].text + (isCondition ? "" : isTags ? ", " : " ");
    const after = input.value.slice(end).replace(isTags ? /^[\s,]+/ : /^ /, "");
    input.value = input.value.slice(0, start) + text + after;
    input.setSelectionRange(start + text.length, start + text.length);
    input.dispatchEvent(new Event("change", { bubbles: true }));
    if (isCondition) open(true); else close();
  }

  input.on("input", () => open(false));
  input.on("blur", close);
  input.on("keydown", event => {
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
  })
}

// Every input field with [data-complete] is augmented with auto-completion
$$("input[data-complete]").forEach(complete)

// Some choices have a field: typing there also chooses them.
for (const [field, choice] of [
  ["#people", "input[name=see][value=people]"],
  ["#sidebar-tag", "input[name=sidebar][value=tag]"],
])
  for (const event of ["input", "change"])
    $(field)?.on(event, ({ target }) => {
      if (target.value.trim()) $(choice).checked = true
    })

// The menu beside "Add" closes with a click elsewhere, Escape, or when Tab leaves it.
const menu = $("#add details")

if (menu) {
  document.on("click", ({ target }) => { if (!menu.contains(target)) menu.open = false })
  menu.on("focusout", ({ relatedTarget: next }) => {
    if (next && !menu.contains(next)) menu.open = false
  })
  menu.on("keydown", ({ key }) => {
    if (key !== "Escape") return
    menu.open = false
    menu.$("summary").focus()
  })
}
