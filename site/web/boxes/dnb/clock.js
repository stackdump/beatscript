// The box's clock: a tick every 30 ms while it plays. A worker's timer keeps going when the page is hidden; the page's own does not.
let t;onmessage=e=>{clearInterval(t);if(e.data)t=setInterval(()=>postMessage(0),30)}
