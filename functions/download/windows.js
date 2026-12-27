const repo = "schemburkar/scriblers.app";
const releases = `https://github.com/${repo}/releases`;

// Only the latest public release is eligible. Keep draft builds out of the download path.
export async function onRequest() {
  try {
    const response = await fetch(`https://api.github.com/repos/${repo}/releases/latest`, {
      headers: { Accept: "application/vnd.github+json", "User-Agent": "Scriblers-Downloads" },
      cf: { cacheEverything: true, cacheTtl: 300 },
      signal: AbortSignal.timeout(5000),
    });
    if (response.ok) {
      const release = await response.json();
      const version = /^v(\d+\.\d+\.\d+)$/.exec(release.tag_name)?.[1];
      if (version && !release.draft && !release.prerelease) {
        const name = `Scriblers_${version}_x64_en-US.msi`;
        if (release.assets.some(asset => asset.name === name && asset.state === "uploaded")) {
          return Response.redirect(`${releases}/download/v${version}/${name}`, 302);
        }
      }
    }
  } catch {
    // A timeout or rate limit should still leave the release page reachable.
  }
  return Response.redirect(`${releases}/latest`, 302);
}
