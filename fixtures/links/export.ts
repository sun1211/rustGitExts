/**
 * Exports `$SRC` links/avatars results to `fixtures/links/cases.json` (P2-06).
 * Run from `packages/core`:  pnpm exec vite-node ../../fixtures/links/export.ts
 * Sections: md5 (md5Hex over seeded texts of every length around block borders), avatars (every URL function over seeded
 * emails and sizes), definitions (parseLinkDefinitions over stored texts), links (findRevisionLinks over seeded rules and
 * contexts). Left out on purpose (the Rust regex engine differs, see libs/links/src/links.rs): look-around and
 * back-references, and Unicode input to patterns with `\d`, `\w`, `\b`, `.`.
 */
import { writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { getAvatarUrlCandidates, getGithubAvatarUrl, getGithubEmailAvatarUrl, getGravatarUrl, isGithubIdenticon } from "../../packages/core/src/features/avatars/avatar-sources.js";
import { md5Hex } from "../../packages/core/src/features/avatars/md5.js";
import { LINK_TEMPLATES, findRevisionLinks, parseLinkDefinitions, type LinkContext, type LinkDefinition } from "../../packages/core/src/features/external-links/links.js";

const here = dirname(fileURLToPath(import.meta.url));

function prng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const random = prng(2028);
const int = (n: number): number => Math.floor(random() * n);
const pick = <T>(items: readonly T[]): T => items[int(items.length)] as T;

const md5 = [...Array.from({ length: 200 }, (_, length) => "x".repeat(length)), "", "é", "😀", "Zoë Ünï", "日本語"].map((text) => ({ text, hash: md5Hex(text) }));
for (let i = 0; i < 100; i += 1) {
  const text = Array.from({ length: int(150) }, () => pick(["a", "Z", " ", "é", "😀", "\n", "0", "-", "@", "ß"])).join("");
  md5.push({ text, hash: md5Hex(text) });
}

const LOCALS = ["octocat", "Octo.Cat", "12345+octocat", "0+x", "007+bob", "1+2+x", "12+", "+x", "a+b", "x@y", "", " ", "é", "😀", "a b", "Test", "A_B-c", "9", "99999999999999999999+z"];
const DOMAINS = ["users.noreply.github.com", "USERS.NOREPLY.GITHUB.COM", "Users.NoReply.GitHub.com", "example.com", "users.noreply.github.com.evil.com", "xusers.noreply.github.com", "users.noreply.github.co", "ſers.noreply.github.com", "users.noreply.gıthub.com", "users.noreply.GİTHUB.com"];
const PAD = ["", "", "", " ", "\t", "\u00a0", "\ufeff", "\u0085", "\u2028"];
const emails: string[] = [];
for (let i = 0; i < 400; i += 1) emails.push(`${pick(PAD)}${pick(LOCALS)}@${pick(DOMAINS)}${pick(PAD)}`);
emails.push("", "   ", "no-at-sign", "A@B.C", "İ@x.com", "ΑΣ@x.com", "ΑΣ ", "a+b=c d@x.com", "\u212a@x.com", "user@users.noreply.github.com\n");
const sizes = [undefined, 16, 32, 64, 420, 0];
const avatars = emails.map((email) => {
  const size = pick(sizes);
  const width = pick([420, 64, 0]);
  const github = size === undefined ? getGithubAvatarUrl(email) : getGithubAvatarUrl(email, size);
  const githubEmail = size === undefined ? getGithubEmailAvatarUrl(email) : getGithubEmailAvatarUrl(email, size);
  const gravatar = size === undefined ? getGravatarUrl(email) : getGravatarUrl(email, size);
  const candidates = size === undefined ? getAvatarUrlCandidates(email) : getAvatarUrlCandidates(email, size);
  return { email, size: size ?? null, width, github: github ?? null, githubEmail, gravatar, candidates, identicon: isGithubIdenticon(githubEmail, width, size ?? 64) };
});
const noEmail = [getAvatarUrlCandidates(undefined), getAvatarUrlCandidates(undefined, 32)];

const valid: LinkDefinition = { name: "n", category: "c", enabled: true, searchIn: ["message"], searchPattern: "#\\d+", nestedPattern: "\\d+", urlTemplate: "https://x/{0}" };
const stored: (string | null)[] = [null, "", "not json", "{}", "[]", "null", "[1]", JSON.stringify([valid, { nope: 1 }, null, 5, "x"])];
for (let i = 0; i < 80; i += 1) {
  const item: Record<string, unknown> = { ...valid };
  const roll = int(10);
  if (roll === 0) item["name"] = 1;
  if (roll === 1) delete item["category"];
  if (roll === 2) item["enabled"] = "true";
  if (roll === 3) item["searchIn"] = "message";
  if (roll === 4) item["searchIn"] = ["message", 3, "bogus", "localBranch", null, "remoteBranch", "message"];
  if (roll === 5) item["nestedPattern"] = null;
  if (roll === 6) item["urlTemplate"] = 7;
  if (roll === 7) item["searchPattern"] = false;
  stored.push(JSON.stringify([valid, item, valid]));
}
const definitions = stored.map((text) => ({ text, parsed: parseLinkDefinitions(text === null ? undefined : text) }));

// ASCII-only texts feed `\d`/`\w` patterns; Unicode texts only the Unicode-safe patterns
const ASCII_WORDS = ["fix", "#12", "#7", "#007", "ABC-42", "feature/ABC-42-thing", "JIRA-1", "x-9", "main", "release/1.2", "a#1b#2", "", " ", "(#3)", "{0}", "ABC-42 ABC-42", "aa-11 bb-22"];
const UNI_WORDS = ["é", "😀 fix", "Zoë #1", "проект-1", "日本 abc", "a😀b"];
const ASCII_RULES: [string, string][] = [
  ["#\\d+", "\\d+"], ["#\\d+", ""], ["[A-Z]+-\\d+", ""], ["[A-Z][A-Z0-9]+-\\d+", ""], ["(\\w+)-(\\d+)", ""], ["(?:ABC|JIRA)-(\\d+)", "\\d+"],
  ["[a-z]+", ""], ["\\d+", "[1-9]\\d*"], ["a*", ""], ["x?", "y"], ["(", ""], ["#\\d+", "("], ["[", "x"], ["#(\\d)(\\d)?", ""], ["\\bfix\\b", ""], ["^main$", ""], ["#\\d+$", ""],
];
const UNI_RULES: [string, string][] = [["[a-z]+", ""], ["😀", ""], ["é", ""], ["[а-я]+-[0-9]+", ""], ["日本", ""], ["", ""]];
const TEMPLATES = ["https://x/{0}", "https://x/{1}/{2}", "{0}{0}", "{00}", "{000}", "{01}", "{1}", "{2}", "{99}", "{99999999999999999999}", "{x}", "{", "}", "{{0}}", "{ 0}", "{0 }", "{-1}", "x", "{1}{2}{3}", "😀{0}", "{0}}{", "a{", "{}"];
const links = Array.from({ length: 600 }, () => {
  const unicode = random() < 0.25;
  const [searchPattern, nestedPattern] = pick(unicode ? UNI_RULES : ASCII_RULES);
  const words = unicode ? UNI_WORDS : ASCII_WORDS;
  const targets = (["message", "localBranch", "remoteBranch"] as const).filter(() => random() < 0.6);
  const rules: LinkDefinition[] = Array.from({ length: 1 + int(2) }, () => ({
    name: "r", category: "c", enabled: random() < 0.9, searchIn: targets, searchPattern, nestedPattern, urlTemplate: random() < 0.05 ? "" : pick(TEMPLATES),
  }));
  const context: LinkContext = { message: pick(words) + " " + pick(words), localBranches: Array.from({ length: int(3) }, () => pick(words)), remoteBranches: Array.from({ length: int(3) }, () => pick(words)) };
  return { rules, context, links: findRevisionLinks(rules, context) };
});
const templates = { templates: LINK_TEMPLATES, found: findRevisionLinks(LINK_TEMPLATES, { message: "Fix #12 ABC-7", localBranches: ["feature/XY1-33"], remoteBranches: ["origin/ZZ-1"] }) };

writeFileSync(join(here, "cases.json"), JSON.stringify({ md5, avatars, noEmail, definitions, links, templates }));
console.log(`md5=${md5.length} avatars=${avatars.length} definitions=${definitions.length} links=${links.length}`);
