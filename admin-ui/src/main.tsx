import React from "react";
import { createRoot } from "react-dom/client";
import "@mantine/core/styles.css";
import "./styles/tokens.css";
import "./styles/operations.css";
import "./styles/app.css";
import { App } from "./app/App";
import { AppProviders } from "./app/providers";

const root = document.getElementById("root");
if (!root) throw new Error("missing root element");

createRoot(root).render(
  <React.StrictMode>
    <AppProviders>
      <App />
    </AppProviders>
  </React.StrictMode>,
);
