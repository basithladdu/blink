// Writes the Winget and Scoop files for one version. Usage: node packaging/make-lists.mjs 0.10.0 path/to/Blink-Setup.exe
// Nothing is sent. The address must have the version in it: both lists keep the fingerprint, so a
// file that changes under the same address would stop installing.
import fs from 'fs'; import crypto from 'crypto'; import path from 'path'; import { fileURLToPath } from 'url';
const [version, setup] = process.argv.slice(2), here = path.dirname(fileURLToPath(import.meta.url));
const hash = crypto.createHash('sha256').update(fs.readFileSync(setup)).digest('hex');
const site = 'https://blink.wedevit.in', url = `${site}/Blink-Setup-${version}.exe`;
const short = 'A free screenshot app: capture, mark, hide private details, copy text and record the screen.';
const winget = (kind, body) => fs.writeFileSync(path.join(here, 'winget', `WEDEVIT.Blink${kind === 'version' ? '' : kind === 'installer' ? '.installer' : '.locale.en-US'}.yaml`),
  `# yaml-language-server: $schema=https://aka.ms/winget-manifest.${kind}.1.10.0.schema.json\n\nPackageIdentifier: WEDEVIT.Blink\nPackageVersion: ${version}\n${body}ManifestType: ${kind}\nManifestVersion: 1.10.0\n`);
winget('version', 'DefaultLocale: en-US\n');
winget('installer', `InstallerType: nullsoft\nScope: user\nInstallModes:\n- interactive\n- silent\nUpgradeBehavior: install\nProductCode: Blink\nInstallers:\n- Architecture: x64\n  InstallerUrl: ${url}\n  InstallerSha256: ${hash.toUpperCase()}\n`);
winget('defaultLocale', `PackageLocale: en-US\nPublisher: WEDEVIT PRIVATE LIMITED\nPublisherUrl: https://www.wedevit.in\nPublisherSupportUrl: ${site}/#support\nPrivacyUrl: ${site}/privacy\nPackageName: Blink\nPackageUrl: ${site}\nLicense: AGPL-3.0\nLicenseUrl: https://github.com/basithladdu/blink/blob/blink/LICENSE\nShortDescription: '${short}'\nDescription: Blink is a free screenshot app for Windows, built on enquadre by Microck.\nMoniker: blink\nTags:\n- screenshot\n- screen-recorder\n- annotation\n- ocr\n`);
fs.writeFileSync(path.join(here, 'scoop', 'blink.json'), JSON.stringify({
  version, description: short, homepage: site, license: 'AGPL-3.0-only',
  architecture: { '64bit': { url: `${url}#/dl.7z`, hash } },
  pre_install: 'Remove-Item "$dir\\`$PLUGINSDIR", "$dir\\Uninstall.exe*" -Force -Recurse -ErrorAction SilentlyContinue',
  shortcuts: [['Blink.exe', 'Blink']],
  checkver: { url: `${site}/latest.json`, regex: 'v([\\d.]+)' },
  autoupdate: { architecture: { '64bit': { url: `${site}/Blink-Setup-$version.exe#/dl.7z` } } },
}, null, 2) + '\n');
