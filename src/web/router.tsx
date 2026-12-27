import { BrowserRouter, Route, Routes } from "react-router-dom";
import { Layout } from "./layout";
import { Home } from "./home";
import { DownloadThanks } from "./download-thanks";
import { latestRelease } from "./data";
import { useEffect } from "react";
import "../App.css";

// Local Vite previews and static mirrors can run without Pages Functions.
function DownloadRedirect() {
  useEffect(() => window.location.replace(latestRelease), []);
  return <a href={latestRelease}>Download Scriblers for Windows</a>;
}

export const WebRouter = () => {
  return (
    <BrowserRouter>
      <Routes>
        <Route element={<Layout />}>
          <Route path="/" element={<Home />} />
          <Route path="/download-thanks" element={<DownloadThanks />} />
          <Route path="/download/windows" element={<DownloadRedirect />} />
        </Route>
      </Routes>
    </BrowserRouter>
  );
};
