// An album page's cover (docs/beatscript/album.md): each track's real waveform, from its render on this site, one band a
// track in the album's order. Nothing is drawn for a track whose audio does not load: no stand-in, no guess.
(function () {
  var c = document.getElementById('album-cover');
  if (!c || !c.getContext) { return; }
  var cids = (c.getAttribute('data-cids') || '').split(' ').filter(Boolean);
  if (!cids.length) { return; }
  var g = c.getContext('2d'), W = c.width, H = c.height, band = H / cids.length;
  var AC = window.AudioContext || window.webkitAudioContext;
  if (!AC) { return; }
  var ac = new AC();
  g.fillStyle = '#070b12';
  g.fillRect(0, 0, W, H);
  cids.forEach(function (cid, i) {
    fetch('/api/render/' + cid + '?format=opus').then(function (r) {
      if (!r.ok) { throw new Error(r.status); }
      return r.arrayBuffer();
    }).then(function (b) {
      return ac.decodeAudioData(b);
    }).then(function (buf) {
      var d = buf.getChannelData(0), cols = W, step = Math.max(1, Math.floor(d.length / cols));
      var mid = band * i + band / 2, hue = (i * 360 / cids.length + 170) % 360;
      g.fillStyle = 'hsl(' + hue + ',70%,62%)';
      for (var x = 0; x < cols; x++) {
        var s = 0;
        for (var k = 0; k < step; k++) { var v = d[x * step + k] || 0; s += v * v; }
        var h = Math.min(1, Math.sqrt(s / step) * 3) * (band / 2 - 2);
        g.fillRect(x, mid - h, 1, Math.max(1, 2 * h));
      }
    }).catch(function () {});
  });
})();
