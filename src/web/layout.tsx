import { ArrowDownToLine, ArrowUpRight, Moon, Sun } from "lucide-react";
import { useState } from "react";
import { Link, Outlet } from "react-router-dom";
import { latestRelease, repository, windowsInstaller } from "./data";
import "./site.css";

export function Layout() {
  const [dark, setDark] = useState(() => localStorage.getItem("scriblers-site-theme") === "dark");

  return (
    <div className="scriblers-site" data-theme={dark ? "dark" : "light"}>
      <header className="site-header">
        <nav className="site-nav" aria-label="Main navigation">
          <Link className="site-wordmark" to="/"><img src="/Square71x71Logo.png" width="32" height="32" alt="" /> Scriblers</Link>
          <div className="site-nav-actions">
            <a className="site-nav-features" href="/#features">Features</a>
            <a href={repository}>GitHub <ArrowUpRight size={14} /></a>
            <button
              className="site-theme"
              type="button"
              aria-label={dark ? "Switch to light theme" : "Switch to dark theme"}
              onClick={() => {
                localStorage.setItem("scriblers-site-theme", dark ? "light" : "dark");
                setDark(!dark);
              }}
            >
              {dark ? <Sun size={17} /> : <Moon size={17} />}
            </button>
            <a className="site-nav-download" href={windowsInstaller}><ArrowDownToLine size={15} /> Download</a>
          </div>
        </nav>
      </header>
      <Outlet />
      <footer className="site-footer">
        <div><Link className="site-wordmark" to="/">Scriblers</Link><span>Open-source plain-text notepad</span></div>
        <div><Link to="/download-thanks">Install guide</Link><a href={latestRelease}>Releases</a><a href={repository}>GitHub <ArrowUpRight size={13} /></a></div>
      </footer>
    </div>
  );
}
