// SPDX-FileCopyrightText: 2026 mitsuchikun-ctrl
// SPDX-License-Identifier: GPL-3.0-or-later
import assert from "node:assert/strict";
import { test } from "node:test";
import { baseName } from "../src/paths.ts";
import { check, compareVersions, parseVersion, readReply } from "../src/update-check.ts";

const reply = (tag: unknown, more: object = {}) => JSON.stringify({ tag_name: tag, draft: false, prerelease: false, ...more });
const odd = { kind: "failed", reason: "odd" };

test("versions compare as numbers", () => {
  const newer = (a: string, b: string) => compareVersions(parseVersion(a)!, parseVersion(b)!);
  assert.ok(newer("0.1.10", "0.1.9") > 0);
  assert.ok(newer("v0.2.0", "0.1.99") > 0);
  assert.ok(newer("1.0.0", "0.99.99") > 0);
  assert.equal(newer("v0.1.0", "0.1.0"), 0);
  assert.ok(newer("0.0.9", "0.1.0") < 0);
});

test("newer, same and older releases", () => {
  assert.deepEqual(readReply(200, reply("v0.1.10"), "0.1.9"), { kind: "newer", latest: "0.1.10", current: "0.1.9" });
  assert.deepEqual(readReply(200, reply("v0.1.1"), "0.1.1"), { kind: "latest", current: "0.1.1" });
  assert.deepEqual(readReply(200, reply("v0.1.0"), "0.1.1"), { kind: "latest", current: "0.1.1" });
});

test("malformed, prerelease, draft and missing tags are not believed", () => {
  for (const tag of ["", "v1", "1.2", "1.2.3.4", "v1.2.3-beta", " v1.2.3", "v1.2.3\n", "V1.2.3", 123, null, ["1.2.3"], {}])
    assert.deepEqual(readReply(200, reply(tag), "0.1.1"), odd, JSON.stringify(tag));
  assert.deepEqual(readReply(200, reply("v9.0.0", { prerelease: true }), "0.1.1"), odd);
  assert.deepEqual(readReply(200, reply("v9.0.0", { draft: true }), "0.1.1"), odd);
  for (const body of ["", "null", "[]", "42", "{}", "<html>", '{"message":"Not Found"}', '{"tag_name":'])
    assert.deepEqual(readReply(200, body, "0.1.1"), odd, body);
});

test("huge and hostile strings", () => {
  for (const tag of ["9".repeat(100_000), `v1.2.${"9".repeat(40)}`, "v9.9.9<script>alert(1)</script>", "https://example.com/v9.9.9"])
    assert.deepEqual(readReply(200, reply(tag), "0.1.1"), odd);
  assert.deepEqual(readReply(200, reply("v9.9.9", { body: "x".repeat(2_000_000) }), "0.1.1"), odd);
  const found = readReply(200, reply("v9.9.9", { body: "<b>notes</b>", html_url: "https://example.com" }), "0.1.1");
  assert.deepEqual(found, { kind: "newer", latest: "9.9.9", current: "0.1.1" });
});

test("status codes", () => {
  for (const status of [403, 429]) assert.deepEqual(readReply(status, "", "0.1.1"), { kind: "failed", reason: "limited" });
  for (const status of [301, 404, 500]) assert.deepEqual(readReply(status, reply("v9.0.0"), "0.1.1"), odd);
});

test("offline and timeout", async () => {
  const offline = async () => {
    throw new TypeError("Load failed");
  };
  assert.deepEqual(await check(offline, "0.1.1"), { kind: "failed", reason: "offline" });
  const hang = (signal: AbortSignal) =>
    new Promise<never>((_, reject) => signal.addEventListener("abort", () => reject(signal.reason)));
  assert.deepEqual(await check(hang, "0.1.1", 5), { kind: "failed", reason: "timeout" });
  const slowBody = async (signal: AbortSignal) => ({ status: 200, text: () => hang(signal) });
  assert.deepEqual(await check(slowBody, "0.1.1", 5), { kind: "failed", reason: "timeout" });
});

test("on Windows a newer release needs a Windows installer", () => {
  const assets = (...names: unknown[]) => reply("v9.0.0", { assets: names.map((name) => ({ name })) });
  const newer = { kind: "newer", latest: "9.0.0", current: "0.1.1" };
  const latest = { kind: "latest", current: "0.1.1" };
  assert.deepEqual(readReply(200, assets("Pulp.dmg", "Pulp_9.0.0_x64-setup.exe"), "0.1.1", "windows"), newer);
  assert.deepEqual(readReply(200, assets("PULP-SETUP.EXE"), "0.1.1", "windows"), newer);
  assert.deepEqual(readReply(200, assets("Pulp.dmg", "setup.exe.sig", "a-setup.exe.zip", 7, null), "0.1.1", "windows"), latest);
  for (const hostile of [undefined, null, "x-setup.exe", 42, {}, { name: "x-setup.exe" }, [null], ["x-setup.exe"], [{ name: ["x-setup.exe"] }]])
    assert.deepEqual(readReply(200, reply("v9.0.0", { assets: hostile }), "0.1.1", "windows"), latest, JSON.stringify(hostile));
  // The Mac asks for no installer.
  assert.deepEqual(readReply(200, assets("Pulp.dmg"), "0.1.1"), newer);
});

test("on Linux a newer release needs an AppImage or a .deb", () => {
  const assets = (...names: unknown[]) => reply("v9.0.0", { assets: names.map((name) => ({ name })) });
  const newer = { kind: "newer", latest: "9.0.0", current: "0.1.1" };
  const latest = { kind: "latest", current: "0.1.1" };
  for (const name of ["Pulp_9.0.0_amd64.AppImage", "Pulp_9.0.0_amd64.deb", "PULP.APPIMAGE", "x.DEB"])
    assert.deepEqual(readReply(200, assets("Pulp.dmg", name), "0.1.1", "linux"), newer, name);
  assert.deepEqual(readReply(200, assets("Pulp.dmg", "a-setup.exe", "x.AppImage.sig", "x.deb.zip", "deb", 7, null), "0.1.1", "linux"), latest);
  assert.deepEqual(readReply(200, reply("v9.0.0"), "0.1.1", "linux"), latest);
  // Neither system takes the other's.
  assert.deepEqual(readReply(200, assets("Pulp.AppImage"), "0.1.1", "windows"), latest);
});

test("check passes the installer rule on", async () => {
  const get = async () => ({ status: 200, text: async () => reply("v9.0.0", { assets: [] }) });
  assert.equal((await check(get, "0.1.1", 1000, "windows")).kind, "latest");
  assert.equal((await check(get, "0.1.1")).kind, "newer");
});

test("file names from paths", () => {
  assert.equal(baseName("/Users/a/b.pdf", false), "b.pdf");
  assert.equal(baseName("/Users/a/odd\\name.pdf", false), "odd\\name.pdf");
  assert.equal(baseName("C:\\Users\\a\\b.pdf", true), "b.pdf");
  assert.equal(baseName("\\\\server\\share\\b.pdf", true), "b.pdf");
  assert.equal(baseName("C:\\Users/a\\mixed/b.pdf", true), "b.pdf");
  assert.equal(baseName("b.pdf", true), "b.pdf");
});
