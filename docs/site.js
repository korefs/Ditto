// Use a direct link only when the platform has a single matching package.
const primary = document.querySelector("#primary");
const secondary = document.querySelector("#secondary");
const agent = navigator.userAgent;
const mac = /Macintosh/.test(agent) && !navigator.maxTouchPoints;
const windows = /Windows NT/.test(agent) && /Win64|WOW64/.test(agent) && !/ARM/i.test(agent);
const linux = /Linux x86_64/.test(agent) && !/Android/.test(agent);

if (mac) document.querySelector("[data-key]").textContent = "Option";
if (windows || mac || linux) {
  const platform = windows ? "Windows" : mac ? "macOS" : "Linux";
  primary.querySelector("span").textContent = "Baixar para " + platform;
  primary.href = windows ? document.querySelector("#windows").href : mac ? "#macos" : "#linux";
  secondary.href = "#baixar";
  secondary.querySelector("span").textContent = "Outros sistemas";
}

const compact = matchMedia("(max-width: 53rem)");
const menu = document.querySelector("#menu");
const menuButton = document.querySelector(".menu-button");

function setMenu(open) {
  menuButton.hidden = !compact.matches;
  menu.hidden = compact.matches && !open;
  menuButton.setAttribute("aria-expanded", String(open));
}

setMenu(false);
compact.addEventListener("change", () => setMenu(false));
menuButton.addEventListener("click", () => {
  setMenu(menu.hidden);
});
document.addEventListener("click", event => {
  if (compact.matches && !menuButton.contains(event.target)) setMenu(false);
});
document.addEventListener("focusin", event => {
  if (compact.matches && !menu.contains(event.target) && event.target !== menuButton) setMenu(false);
});
document.addEventListener("keydown", event => {
  if (event.key === "Escape" && compact.matches && !menu.hidden) {
    setMenu(false);
    menuButton.focus();
  }
});

// Thin strands that cross at different points, like the waves on Ditto's home screen.
const wave = document.querySelector(".wave g");
for (let i = 0; i < 36; i++) {
  const t = i / 35;
  const path = document.createElementNS("http://www.w3.org/2000/svg", "path");
  path.setAttribute("d", `M-20 ${116 - t * 26}
    C120 ${30 + t * 275} 195 ${295 - t * 375} 340 ${105 - t * 10}
    S540 110 720 110 S1010 ${65 + t * 120} 1100 ${105 - 12 * t}
    S1300 ${295 - t * 305} 1460 ${68 + t * 85}`);
  path.setAttribute("opacity", .23 + .54 * t ** 3);
  wave.append(path);
}

const motion = matchMedia("(prefers-reduced-motion: reduce)");
const demo = document.querySelector(".demo");
const phrase = document.querySelector("#phrase");
const sentence = phrase.textContent;
const words = sentence.split(" ");
const step = document.querySelector("#step");
const simulate = document.querySelector("#simulate");
const shortcut = document.querySelector("[data-key]").textContent;

function label(button, playing, text) {
  button.querySelector("use").setAttribute("href", playing ? "#pause" : "#play");
  button.querySelector("span").textContent = text;
}

// The preview grows while the key is held. Release inserts the whole sentence at once.
let timer;
let position = 0;
function nextWord() {
  if (position > words.length) {
    demo.classList.remove("dictating");
    demo.classList.add("inserted");
    phrase.textContent = sentence;
    step.textContent = shortcut + " solto · Texto inserido";
    label(simulate, false, "Repetir");
    position = 0;
    timer = null;
    return;
  }
  if (!position) {
    demo.classList.remove("inserted");
    step.textContent = "Segurando " + shortcut + " · Prévia";
  }
  demo.classList.add("dictating");
  phrase.textContent = words.slice(0, position).join(" ") || "…";
  timer = setTimeout(nextWord, position === words.length ? 900 : 420);
  position++;
}

simulate.hidden = false;
simulate.addEventListener("click", () => {
  if (timer) {
    clearTimeout(timer);
    timer = null;
    demo.classList.add("paused");
    label(simulate, false, "Continuar");
  } else {
    demo.classList.remove("paused");
    label(simulate, true, "Pausar");
    nextWord();
  }
});

const video = document.querySelector(".styles video");
const animations = document.querySelector("#animations");
let autoplay = !motion.matches;
function updateVideo() {
  const rect = video.getBoundingClientRect();
  if (!autoplay || rect.bottom < 0 || rect.top > innerHeight) {
    video.pause();
  } else {
    video.play().catch(() => label(animations, false, "Ver animações"));
  }
}

video.addEventListener("play", () => label(animations, true, "Pausar animações"));
video.addEventListener("pause", () => label(animations, false, "Ver animações"));
function videoFallback() {
  animations.hidden = true;
  video.hidden = true;
  document.querySelector("#styles-fallback").hidden = false;
}
video.addEventListener("error", videoFallback);
animations.addEventListener("click", () => {
  autoplay = video.paused;
  updateVideo();
});
motion.addEventListener("change", () => {
  autoplay = !motion.matches;
  updateVideo();
});
if (video.error) {
  videoFallback();
} else if ("IntersectionObserver" in window) {
  video.controls = false;
  animations.hidden = false;
  new IntersectionObserver(updateVideo).observe(video);
}
