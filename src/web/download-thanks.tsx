import { ArrowDownToLine, ArrowLeft } from "lucide-react";
import { Link } from "react-router-dom";
import { latestRelease, windowsInstaller } from "./data";

export function DownloadThanks() {
  return (
    <main className="site-main">
      <section className="site-bottom download-page">
        <h1>Scriblers for Windows</h1>
        <p>Use the MSI installer for 64-bit Windows. Windows may ask for administrator approval.</p>
        <a className="site-primary" href={windowsInstaller}><ArrowDownToLine size={17} /> Download MSI · x64</a>
        <p>Already have Scriblers? Use Help → Check for Updates to keep your existing installation type.</p>
        <a className="site-inline" href={latestRelease}>Release notes and all installers</a>
        <Link className="site-inline" to="/"><ArrowLeft size={15} /> Back to Scriblers</Link>
      </section>
    </main>
  );
}
