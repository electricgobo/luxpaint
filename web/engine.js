// The light engine's own thread. It gets [run, room] when a room begins and [run, question, numbers] for everything else, and sends back [run, answer, numbers].
import start, { Mind } from "./luxpaint.js";
const queue = []; let mind = null, room = null, now = 0, awake = false, loaded = false;
const say = (head, numbers) => { const n = numbers ?? new Float32Array(); postMessage([now, head, n], [n.buffer]); };
const wake = () => { if (loaded && !awake) { awake = true; setTimeout(work); } };
let got; const code = new Promise(r => got = r);      // the first message is the program itself, prepared by the page
onmessage = e => { if (got) { got(e.data); got = null; return; } queue.push(e.data); wake(); };
// only the newest question counts, and only the newest place of the hand; what takes hold of a light or lets go of it is always done
const kind = text => { const h = JSON.parse(text); return "to" in h ? (h.end ? "end" : "drag") : "grab" in h ? "grab" : "tell" in h ? "tell" : "solve"; };
function next() {
  while (queue.length) {
    const job = queue.shift(); if (job.length === 2) return job;
    if (queue.some(j => j.length === 2)) continue;
    const k = kind(job[1]); if (k === "solve" && queue.some(j => kind(j[1]) === "solve") || k === "drag" && queue.length && ["drag", "end"].includes(kind(queue[0][1]))) continue;
    return job;
  }
}
function begin() { const was = mind; mind = null; mind = was ? was.follow(room) : new Mind(room); say('{"kind":"ready"}'); }
function work() {
  awake = false; const job = next();
  try {
    if (!job) { if (mind?.idle()) wake(); return; }      // nothing to do: looks ahead at the shadows of small things
    now = job[0]; if (job.length === 2) { room = job[1]; begin(); } else mind.ask(job[1], job[2], say);
  } catch (e) { console.error(e); mind = null; say('{"kind":"failed","text":"The light couldn’t be worked out."}'); try { if (job?.length === 3) begin(); } catch (e) { console.error(e); } }
  wake();
}
const ready = await code; await start(ready instanceof WebAssembly.Module ? { module_or_path: ready } : undefined); loaded = true; wake();
