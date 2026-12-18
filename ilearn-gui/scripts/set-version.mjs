import fs from "node:fs";
import path from "node:path";

const version = process.argv[2];
if (!version || !/^\d+\.\d+\.\d+$/.test(version)) {
  console.error("usage: node scripts/set-version.mjs <major.minor.patch>");
  process.exit(1);
}

const guiRoot = path.resolve(import.meta.dirname, "..");
const repoRoot = path.resolve(guiRoot, "..");

function readJson(file) {
  return JSON.parse(fs.readFileSync(file, "utf8"));
}

function writeJson(file, value) {
  fs.writeFileSync(file, JSON.stringify(value, null, 2) + "\n", "utf8");
}

const packagePath = path.join(guiRoot, "package.json");
const packageJson = readJson(packagePath);
packageJson.version = version;
writeJson(packagePath, packageJson);

const lockPath = path.join(guiRoot, "package-lock.json");
const lock = readJson(lockPath);
lock.version = version;
if (lock.packages?.[""]) lock.packages[""].version = version;
writeJson(lockPath, lock);

const desktopCargoPath = path.join(repoRoot, "ilearn-desktop", "Cargo.toml");
const desktopCargo = fs.readFileSync(desktopCargoPath, "utf8");
const nextDesktopCargo = desktopCargo.replace(
  /^version = "[^"]+"$/m,
  `version = "${version}"`,
);
if (nextDesktopCargo === desktopCargo) {
  console.error("failed to update ilearn-desktop/Cargo.toml version");
  process.exit(1);
}
fs.writeFileSync(desktopCargoPath, nextDesktopCargo, "utf8");

console.log(`app version set to ${version}`);
