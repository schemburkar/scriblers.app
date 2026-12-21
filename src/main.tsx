import React from "react";
import ReactDOM from "react-dom/client";
const root = ReactDOM.createRoot(document.getElementById("root") as HTMLElement);

if (__IS_WEB__) {
  void import("./web/router").then(({ WebRouter }) => {
    root.render(<React.StrictMode><WebRouter /></React.StrictMode>);
  });
} else {
  void import("./App").then(({ default: App }) => {
    root.render(<React.StrictMode><App /></React.StrictMode>);
  });
}
