// Tropical forever's service worker, for /boxes/tropical/ and nothing else. What it does is in ../shell/worker.js; V is written by site/scripts/boxes-stamp.mjs.
const NAME = "tropical";
const V = "c206bf78";
const FILES = ["./", "box.css", "box.js", "clock.js", "../shell/shell.css", "../shell/shell.js", "../shell/embed.js", "../boxes.json", "manifest.webmanifest", "apple-touch-icon.png", "icons/icon-192.png", "icons/icon-512.png", "icons/maskable-512.png"];
importScripts("../shell/worker.js");
