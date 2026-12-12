import React from "react";
import ReactDOM from "react-dom/client";
import "./styles/app.css";
import { PillApp } from "./components/PillApp";

ReactDOM.createRoot(document.getElementById("pill-root")!).render(
  <React.StrictMode>
    <PillApp />
  </React.StrictMode>,
);
