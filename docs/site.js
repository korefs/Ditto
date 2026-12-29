// Keep the original English markup for switching back without a page reload.
const fields = Array.from(document.querySelectorAll("[data-i18n]"), element => {
  const [key, attribute] = element.dataset.i18n.split(":");
  const original = attribute ? element.getAttribute(attribute) : element.innerHTML;
  return { element, key, attribute, original };
});
const selector = document.querySelector("#language");
const languageLabel = document.querySelector(".language");
const video = document.querySelector(".styles video");
const primary = document.querySelector("#primary");
const secondary = document.querySelector("#secondary");
const agent = navigator.userAgent;
const mac = /Macintosh/.test(agent) && !navigator.maxTouchPoints;
const windows = /Windows NT/.test(agent) && /Win64|WOW64/.test(agent) && !/ARM/i.test(agent);
const linux = /Linux x86_64/.test(agent) && !/Android/.test(agent);

const shortcut = mac ? "Option" : "Alt";
const platform = windows ? "Windows" : mac ? "macOS" : linux ? "Linux" : null;

function preferredLanguage() {
  const selected = new URL(location.href).searchParams.get("lang");
  const locale = selected || navigator.language || navigator.languages?.[0] || "en";
  const code = locale.toLowerCase().split(/[-_]/)[0];
  return Object.hasOwn(languages, code) ? code : "en";
}

function setLanguage(code) {
  const copy = languages[code];
  document.documentElement.lang = code === "pt" ? "pt-BR" : code;
  for (const { element, key, attribute, original } of fields) {
    // Only local copy and the original HTML can supply markup.
    const value = copy[key] ?? original;
    if (attribute) element.setAttribute(attribute, value);
    else element.innerHTML = value;
  }
  selector.value = code;
  languageLabel.querySelector("span").textContent = code.toUpperCase();
  languageLabel.hidden = false;
  document.querySelector("[data-key]").textContent = shortcut;

  // Only Windows has a single matching package.
  if (platform) {
    primary.querySelector("span").textContent = copy.forPlatform(platform);
    primary.href = windows ? document.querySelector("#windows").href : mac ? "#macos" : "#linux";
    secondary.href = "#baixar";
    secondary.querySelector("span").textContent = copy.otherPlatforms;
  }
  // The original video has English labels baked into its two rows.
  video.setAttribute("aria-label", copy.styleNames.join(", "));
  document.querySelector(".style-names").replaceChildren(...copy.styleNames.map(name => {
    const label = document.createElement("span");
    label.textContent = name;
    return label;
  }));
  startDemo(copy);
}

selector.addEventListener("change", () => {
  setLanguage(selector.value);
  if (location.protocol !== "file:") {
    const url = new URL(location.href);
    url.searchParams.set("lang", selector.value);
    history.replaceState(null, "", url);
  }
});
window.addEventListener("languagechange", () => setLanguage(preferredLanguage()));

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

const demo = document.querySelector(".demo");
const phrase = document.querySelector("#phrase");
const step = document.querySelector("#step");
let demoTimer;

// One timer owns the whole sequence, even when the language changes mid-sentence.
function startDemo(copy) {
  clearTimeout(demoTimer);
  let index = 0;
  function dictate() {
    const words = copy.phrases[index].split(" ");
    let count = 0;
    demo.classList.remove("inserted");
    demo.classList.add("dictating");
    step.textContent = copy.preview(shortcut);

    function reveal() {
      phrase.textContent = words.slice(0, ++count).join(" ");
      demoTimer = count < words.length
        ? setTimeout(reveal, 340)
        : setTimeout(insert, 600);
    }
    reveal();
  }
  function insert() {
    demo.classList.replace("dictating", "inserted");
    step.textContent = copy.inserted;
    index = (index + 1) % copy.phrases.length;
    demoTimer = setTimeout(dictate, 2000);
  }
  dictate();
}

setLanguage(preferredLanguage());

function videoFallback() {
  document.querySelector(".style-preview").hidden = true;
  document.querySelector("#styles-fallback").hidden = false;
}
video.addEventListener("error", videoFallback);
if (video.error) videoFallback();
