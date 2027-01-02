// One set of inputs and expected text for the in-process, browser and extension runners.
const { readFileSync } = require("node:fs");
const { join } = require("node:path");

function marked(text) {
  const at = text.indexOf("‸");
  if (at < 0 || at !== text.lastIndexOf("‸")) throw Error(`expected one caret in ${text}`);
  return { text: text.replace("‸", ""), at };
}

function parse(source) {
  const lines = source.replaceAll("\r\n", "\n").split("\n");
  const cases = [];
  let i = 0;
  function field(key) {
    const line = lines[i++];
    if (!line?.startsWith(key + ": ") || !line.slice(key.length + 2).trim()) {
      throw Error(`line ${i}: expected ${key}: ...`);
    }
    return line.slice(key.length + 2);
  }
  function block(key) {
    if (lines[i++] !== key + ":") throw Error(`line ${i}: expected ${key}:`);
    const value = [];
    while (lines[i]?.startsWith("    ")) value.push(lines[i++].slice(4));
    return marked(value.join("\n"));
  }
  while (i < lines.length) {
    if (!lines[i] || lines[i].startsWith("#")) { i++; continue; }
    const cell = field("cell");
    const rule = field("rule");
    if (!/^[a-z][a-z0-9-]*(\/[a-z0-9-]+)+$/.test(cell)) throw Error(`invalid cell: ${cell}`);
    if (!/^[a-z]+\.[a-z-]+$/.test(rule)) throw Error(`${cell}: invalid rule ${rule}`);
    const start = block("start");
    const keys = field("keys").split(" ");
    if (keys.some(k => !["Backspace", "Enter"].includes(k) && !/^[!-~]$/.test(k))) {
      throw Error(`${cell}: unknown key`);
    }
    const then = block("then");
    const popup = field("popup");
    if (popup !== "none") throw Error(`${cell}: unsupported popup predicate`);
    cases.push({ cell, rule, start, keys, then, popup });
  }
  if (!cases.length || new Set(cases.map(c => c.cell)).size !== cases.length) {
    throw Error("empty suite or duplicate cell");
  }
  const inputs = new Map();
  for (const { cell, start, keys } of cases) {
    const input = JSON.stringify([start, keys]);
    if (inputs.has(input)) throw Error(`${cell} repeats the input of ${inputs.get(input)}`);
    inputs.set(input, cell);
  }
  return cases;
}

function serialize(cases) {
  function block({ text, at }) {
    return (text.slice(0, at) + "‸" + text.slice(at)).split("\n").map(s => "    " + s).join("\n");
  }
  return cases.map(c =>
    `cell: ${c.cell}\nrule: ${c.rule}\nstart:\n${block(c.start)}\nkeys: ${c.keys.join(" ")}\nthen:\n${block(c.then)}\npopup: ${c.popup}\n`
  ).join("\n");
}

// Derive indentation from adjacent lines in a finished solution. Keep both
// sides of a mid-line split so a runner cannot lose the existing body.
function corpusCases() {
  const rows = [];
  for (const [context, port, header] of [
    ["function", "ccc19s3", /^fn read_cell\(\).*:$/],
    ["while", "ccc19s3", /^ +while changed:$/],
    ["match", "ccc19s3", / = match .*:$/],
    ["arm", "ccc19s3", / =>$/],
    ["loop", "atcoder_dp_e", /^for .*:$/],
    ["nested-loop", "atcoder_dp_e", /^ +for .*:$/],
    ["reroot", "cf1984e", /\.reroot\($/],
    ["monoid", "cf1984e", /^ +Monoid\($/],
  ]) {
    const lines = readFileSync(join(__dirname, "../../corpus/problems", port, "port.cp"), "utf8").split(/\r?\n/);
    const index = lines.findIndex(line => header.test(line));
    const left = lines[index];
    const body = lines[index + 1];
    const base = left?.match(/^ */)?.[0];
    const indent = base + "    ";
    if (!left || !body?.startsWith(indent) || !/^\S/.test(body.slice(indent.length))) {
      throw Error(`${port}/${context}: expected a header and its indented body`);
    }
    for (const [position, suffix] of [["end", ""], ["split", body.slice(indent.length)]]) {
      rows.push({ cell: `enter/${context}/${position}`, rule: "indent.block",
        start: marked(left + "‸" + suffix), keys: ["Enter"],
        then: marked(left + "\n" + indent + "‸" + suffix), popup: "none" });
    }
    const comment = base + "// " + left.trimStart();
    rows.push({ cell: `enter/${context}/comment`, rule: "indent.not-code",
      start: marked(comment + "‸"), keys: ["Enter"],
      then: marked(comment + "\n" + base + "‸"), popup: "none" });
  }
  return rows;
}

function cases() {
  const rows = parse(readFileSync(join(__dirname, "edit.keys"), "utf8"));
  rows.push(...corpusCases());
  for (const [name, open, close] of [
    ["call", "(", ")"], ["list", "[", "]"], ["brace", "{", "}"],
    ["string", '"', '"'], ["character", "'", "'"],
  ]) {
    for (const [context, left, right] of [["end", "print(", ""], ["nested", "print(", ")"]]) {
      for (const [rule, keys, result] of [
        ["open", [open], open + "‸" + close],
        ["skip", [open, close], open + close + "‸"],
        ["delete", [open, "Backspace"], "‸"],
      ]) {
        rows.push({ cell: `${name}/${context}/${rule}`, rule: `pair.${rule}`,
          start: marked(left + "‸" + right), keys, then: marked(left + result + right), popup: "none" });
      }
    }
  }
  return parse(serialize(rows));
}

module.exports = { parse, serialize, cases };
