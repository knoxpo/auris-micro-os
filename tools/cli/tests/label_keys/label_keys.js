// Checks the cases of label_keys.py with cryptography that is not from us: that of bun, or of node. No package is needed.
// Usage: bun label_keys.js label_keys.txt
//        python3 -I label_keys.py random 100 5 | bun label_keys.js /dev/stdin
const { scryptSync, createECDH } = require("node:crypto");
const { readFileSync } = require("node:fs");

const ORDER = 0xffffffff00000000ffffffffffffffffbce6faada7179e84f3b9cac2fc632551n;

const cases = [];
for (const line of readFileSync(process.argv[2], "utf8").trimEnd().split("\n")) {
  const [name, hex] = [line.slice(0, line.indexOf(" ")), line.slice(line.indexOf(" ") + 1)];
  if (name === "kind") cases.push({});
  cases.at(-1)[name] = Buffer.from(hex, "hex");
}

function same(what, ours, theirs) {
  if (Buffer.compare(Buffer.from(ours), theirs ?? Buffer.from("missing"))) throw new Error(`${what} is different`);
}

function password(code) {
  const parts = [code, "auris app", "auris device"].map((text) => Buffer.from(text));
  return Buffer.concat(parts.flatMap((part) => [Buffer.from([part.length, 0, 0, 0, 0, 0, 0, 0]), part]));
}

function fromTyped(text) {
  const code = text.replace(/[ \t\r\n\u00a0\u202f\u2010-\u2015\u2212-]/g, "").replace(/[a-z]/g, (c) => c.toUpperCase());
  return code.match(/^[A-HJ-NP-Z2-9]{8}$/)?.[0];
}

function fromScanned(text) {
  if (/^AURIS:([2-9]|[1-9][0-9]+):/.test(text)) return "newer";
  return text.match(/^AURIS:1:([A-HJ-NP-Z2-9]{8})$/)?.[1];
}

function fromAnswer(answer) {
  if (answer.length > 0 && answer[0] !== 0) return "newer";
  if (answer.length !== 20) return undefined;
  const [, exponent, r, p] = answer;
  if (exponent > 16 || r > 8 || p > 1) return "newer";
  return exponent === 16 && r === 8 && p === 1 ? "taken" : undefined;
}

const read = {
  typed: (one) => fromTyped(one.typed.toString()),
  scanned: (one) => fromScanned(one.scanned.toString()),
  answer: (one) => fromAnswer(one.answer),
};

const count = {};
for (const one of cases) {
  const kind = one.kind.toString();
  count[kind] = (count[kind] ?? 0) + 1;
  if (read[kind]) {
    const result = read[kind](one) ?? "refused";
    const word = ["taken", "newer", "refused"].includes(result);
    word ? same(result, [1], one[result]) : same("code", result, one.code);
    if (Object.keys(one).length !== 3) throw new Error("more than one result");
    continue;
  }
  if (kind === "code") {
    same("password", password(one.code.toString()), one.password);
    same("qr", `AURIS:1:${one.code}`, one.qr);
    const [exponent, r, p] = one.cost;
    // Without `maxmem`, 64 MiB are refused.
    const cost = { N: 2 ** exponent, r, p, maxmem: 256 * 2 ** 20 };
    same("output", scryptSync(one.password, one.salt, 80, cost), one.output);
  }
  const half = (at) => BigInt("0x" + one.output.subarray(at, at + 40).toString("hex")) % ORDER;
  const [w0, w1] = [half(0), half(40)];
  if (w0 === 0n || w1 === 0n) {
    same("refused", [1], one.refused);
    continue;
  }
  const bytes = (number) => Buffer.from(number.toString(16).padStart(64, "0"), "hex");
  same("w0", bytes(w0), one.w0);
  same("w1", bytes(w1), one.w1);
  const key = createECDH("prime256v1");
  key.setPrivateKey(one.w1);
  same("l", key.getPublicKey(), one.l);
}
console.log("the same:", count);
