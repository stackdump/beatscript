// The radio box's service worker, for /boxes/radio/ and nothing else. The radio needs the network (its stations and its code come from
// the site), so its page is never saved: with no network it says so. What it does is in ../shell/worker.js; V is written by site/scripts/boxes-stamp.mjs.
const NAME = "radio";
const V = "5cfa3e73";
const OFFLINE = "offline.html";
const FILES = ["offline.html", "offline.css", "../boxes.json", "manifest.webmanifest", "apple-touch-icon.png", "icons/icon-192.png", "icons/icon-512.png", "icons/maskable-512.png"];
importScripts("../shell/worker.js");
