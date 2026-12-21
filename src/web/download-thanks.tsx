import { ArrowDownToLine, ArrowLeft } from "lucide-react";
import { Link } from "react-router-dom";
import { windowsInstaller } from "./data";

export function DownloadThanks() {
  return (
    <main className="site-main">
      <section className="site-bottom download-page">
        <h1>Download Scriblers</h1>
        <p>Download the Scriblers installer for Windows.</p>
        <a className="site-primary" href={windowsInstaller}><ArrowDownToLine size={17} /> Download for Windows</a>
        <Link className="site-inline" to="/"><ArrowLeft size={15} /> Back to Scriblers</Link>
      </section>
    </main>
  );
}
