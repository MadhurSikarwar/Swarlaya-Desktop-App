// Runs before the page's own scripts (it is the first thing in <head>).
//
// The website registers a service worker to work offline. In the app every
// file is already on this computer, and a service worker's cached copy of an
// older version after an update would only get in the way, so registering one
// is turned into a no-op and any left from before are removed.
(function () {
  'use strict';
  document.documentElement.classList.add('is-desktop-app');
  var sw = navigator.serviceWorker;
  if (!sw) return;
  try {
    Object.defineProperty(sw, 'register', {
      configurable: true,
      value: function () { return Promise.resolve(undefined); },
    });
  } catch (e) { /* leave it be */ }
  if (sw.getRegistrations) {
    sw.getRegistrations().then(function (regs) {
      regs.forEach(function (r) { r.unregister(); });
    }, function () {});
  }
})();
