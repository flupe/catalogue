// custom js used by other js fragments
// any of this would make any reasonable js developer scream in horror
// but eh

const $  = document.querySelector.bind(document)
const $$ = document.querySelectorAll.bind(document)

// hacks, for convenience
Element.prototype.$ = function(s) { return this.querySelector(s)    }
Element.prototype.$$ = function(s) { return this.querySelectorAll(s) }
EventTarget.prototype.on = function(...args) { this.addEventListener.apply(this, args) }
