import assert from "node:assert/strict";
import { existsSync, readdirSync, readFileSync } from "node:fs";
import { resolve } from "node:path";
import { createDocument } from "@mixmark-io/domino";
import { redirects } from "../redirects.mjs";
import { docsRoot, origin, outputRoot } from "./content.mjs";

const html = new Map();
function collect(directory, prefix = "/") {
  for (const entry of readdirSync(directory, { withFileTypes: true })) {
    if (entry.isDirectory())
      collect(resolve(directory, entry.name), `${prefix}${entry.name}/`);
    else if (entry.name.endsWith(".html"))
      html.set(
        prefix + entry.name,
        createDocument(readFileSync(resolve(directory, entry.name), "utf8")),
      );
  }
}
collect(outputRoot);
const legacy = JSON.parse(
  readFileSync(resolve(docsRoot, "tests/legacy-routes.json"), "utf8"),
);
for (const [path, anchors] of Object.entries(legacy)) {
  const document = html.get(redirects[path] ?? path);
  assert.ok(document, `Missing legacy page: ${path}`);
  for (const anchor of anchors)
    assert.ok(
      document.getElementById(anchor),
      `Missing legacy anchor: ${path}#${anchor}`,
    );
}
const sitemap = readFileSync(resolve(outputRoot, "sitemap.xml"), "utf8");
for (const [path, document] of html) {
  if (path === "/404.html") continue;
  const canonical = origin + (path === "/index.html" ? "/" : path);
  assert.equal(
    document.querySelector("link[rel=canonical]")?.getAttribute("href"),
    canonical,
  );
  assert.equal(
    document.querySelector("meta[property='og:url']")?.getAttribute("content"),
    canonical,
  );
  assert.ok(
    document
      .querySelector("meta[property='og:title']")
      ?.getAttribute("content"),
  );
  assert.ok(
    sitemap.includes(`<loc>${canonical}</loc>`),
    `Missing sitemap entry: ${path}`,
  );
  assert.ok(
    existsSync(resolve(outputRoot, path.slice(1).replace(/\.html$/, ".md"))),
  );
  for (const node of Array.from(
    document.querySelectorAll("a[href], img[src]"),
  )) {
    const href = node.getAttribute("href") ?? node.getAttribute("src");
    const url = new URL(href, origin + path);
    if (url.origin !== origin) continue;
    let destination = redirects[url.pathname] ?? url.pathname;
    if (destination.endsWith("/")) destination += "index.html";
    assert.ok(
      existsSync(resolve(outputRoot, decodeURIComponent(destination.slice(1)))),
      `Broken link: ${path} -> ${href}`,
    );
    if (url.hash && html.has(destination)) {
      assert.ok(
        html
          .get(destination)
          .getElementById(decodeURIComponent(url.hash.slice(1))),
        `Broken anchor: ${path} -> ${href}`,
      );
    }
  }
}
for (const [source, target] of [
  ["../scripts/fatou-installer.sh", "install"],
  ["../scripts/fatou-installer.ps1", "install.ps1"],
  ["../fatou.schema.json", "fatou.schema.json"],
]) {
  assert.deepEqual(
    readFileSync(resolve(outputRoot, target)),
    readFileSync(resolve(docsRoot, source)),
    `${target} differs from its source`,
  );
}
const performance = readFileSync(
  resolve(outputRoot, "guide/performance.md"),
  "utf8",
);
assert.doesNotMatch(
  performance,
  /bench-chart|bench-data|\{\{ (?:benchmark|memory|lsp)-/,
);
assert.match(performance, /\| Tool \|/);
assert.match(performance, /LanguageServer\.jl/);
const home = readFileSync(resolve(outputRoot, "index.md"), "utf8");
const heroText = html
  .get("/index.html")
  .querySelector(".VPHero .text")
  ?.textContent.trim();
assert.ok(heroText, "Missing homepage hero text");
assert.equal(
  home.split("\n")[2],
  heroText,
  "Homepage Markdown hero text differs",
);
assert.match(home, /Find problems early/);
assert.doesNotMatch(home, /layout: home/);
const playground = html.get("/playground.html");
assert.ok(playground, "Missing playground page");
assert.equal(playground.querySelectorAll(".fatou-playground").length, 1);
assert.equal(
  playground.querySelector("#pg-line-width").getAttribute("value"),
  "92",
);
assert.equal(
  playground.querySelector("#pg-indent-width").getAttribute("value"),
  "4",
);
assert.match(
  readFileSync(resolve(outputRoot, "playground/pkg/fatou_wasm.js"), "utf8"),
  /fatou_wasm_bg\.wasm/,
);
assert.deepEqual(
  readFileSync(
    resolve(outputRoot, "playground/pkg/fatou_wasm_bg.wasm"),
  ).subarray(0, 4),
  Buffer.from([0, 97, 115, 109]),
);
const playgroundMarkdown = readFileSync(
  resolve(outputRoot, "playground.md"),
  "utf8",
);
assert.match(
  playgroundMarkdown,
  /\[Open the interactive playground\]\(\/playground\.html\)/,
);
assert.doesNotMatch(playgroundMarkdown, /<FatouPlayground/);
console.log(
  `Validated ${html.size} HTML pages, ${Object.keys(legacy).length} legacy routes, all legacy headings, internal links, Markdown, metadata, and downloads.`,
);
