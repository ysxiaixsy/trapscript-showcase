// Install: put the download for this computer first and mark it, along with its
// setup steps. Without this all four downloads still show, in a fixed order.

const nav = navigator as Navigator & { userAgentData?: { platform?: string } };

function detect(): string | null {
  const platform = nav.userAgentData?.platform || navigator.userAgent;
  if (/android|iphone|ipad|cros/i.test(platform)) return null; // no download for these
  if (/win/i.test(platform)) return "windows";
  if (/mac/i.test(platform)) return "macos";
  if (/linux/i.test(platform)) return "linux";
  return null;
}

const os = detect();
const card = os && document.querySelector<HTMLElement>(`.dl[data-os="${os}"]`);
if (card) {
  card.dataset.suggested = "";
  card.querySelector<HTMLElement>(".dl-pick")!.hidden = false;
  card.parentElement!.prepend(card);
  document.querySelector<HTMLElement>(`.os[data-os="${os}"]`)?.setAttribute("data-suggested", "");
}
