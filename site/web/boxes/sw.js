// The shelf's service worker. Its scope, /boxes/, has the boxes' pages in it, so it answers for the shelf's own files only and leaves
// a box to its own worker. What it does is in shell/worker.js; V is written by site/scripts/boxes-stamp.mjs.
const NAME = "shelf";
const V = "71c1453f";
const FILES = ["./", "shelf.css", "shelf.js", "boxes.json", "manifest.webmanifest", "apple-touch-icon.png", "icons/icon-192.png", "icons/icon-512.png", "icons/maskable-512.png", "radio/og.png", "acid/og.png", "tropical/og.png", "deep/og.png", "dnb/og.png", "bossa/og.png", "likstatik/og.png"];
importScripts("shell/worker.js");
