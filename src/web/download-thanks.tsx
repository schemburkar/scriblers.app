import { ArrowDownToLine, ArrowLeft } from "lucide-react";
import { Link } from "react-router-dom";
import { latestRelease } from "./data";

export function DownloadThanks() {
  return (
    <main className="site-main">
      <section className="site-bottom download-page">
        <h1>Download Scriblers</h1>
        <p>Choose the Windows MSI installer under Assets on the latest release page.</p>
        <a className="site-primary" href={latestRelease}><ArrowDownToLine size={17} /> Go to the latest release</a>
        <Link className="site-inline" to="/"><ArrowLeft size={15} /> Back to Scriblers</Link>
      </section>
    </main>
  );
}
