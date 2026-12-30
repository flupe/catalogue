// custom js used by other js fragments
// any of this would make any reasonable js developer scream in horror
// but eh

{
  // shorthands, for convenience
  Element.prototype.$      = Element.prototype.querySelector
  Element.prototype.$$     = Element.prototype.querySelectorAll
  EventTarget.prototype.on = EventTarget.prototype.addEventListener
}

const $  = document.querySelector.bind(document)
const $$ = document.querySelectorAll.bind(document)
