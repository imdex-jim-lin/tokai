// The guide: copy buttons on code blocks and the contents column following the
// section being read. The page reads fine without it.

const status = document.getElementById("copy-status");

for (const button of document.querySelectorAll("[data-copy-block]")) {
  button.addEventListener("click", async () => {
    const pre = button.parentElement?.querySelector("pre");
    if (!pre) return;
    try {
      await navigator.clipboard.writeText(pre.textContent.trim());
      button.textContent = "Copied";
      button.classList.add("is-done");
      if (status) status.textContent = "Copied to the clipboard.";
      setTimeout(() => {
        button.textContent = "Copy";
        button.classList.remove("is-done");
      }, 2000);
    } catch {
      // Clipboard blocked: select the text instead.
      window.getSelection()?.selectAllChildren(pre);
      if (status) status.textContent = "Press Ctrl+C or Cmd+C to copy the selected text.";
    }
  });
}

// ---- Contents: mark the last section whose heading has scrolled past the nav ----

const links = [...document.querySelectorAll('.toc a[href^="#"]')]
  .map((a) => ({ a, target: document.getElementById(a.getAttribute("href").slice(1)) }))
  .filter((l) => l.target);

let queued = false;
function mark() {
  queued = false;
  const line = 120;
  let current = links[0];
  for (const l of links) if (l.target.getBoundingClientRect().top <= line) current = l;
  for (const l of links) {
    if (l === current) l.a.setAttribute("aria-current", "true");
    else l.a.removeAttribute("aria-current");
  }
}

if (links.length) {
  addEventListener(
    "scroll",
    () => {
      if (!queued) {
        queued = true;
        requestAnimationFrame(mark);
      }
    },
    { passive: true },
  );
  mark();
}
