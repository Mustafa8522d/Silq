import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import "./index.css";
import App from "./App";
import { CountdownOverlay } from "./components/Overlays/CountdownOverlay";
import { RegionSelectorOverlay } from "./components/Overlays/RegionSelectorOverlay";

const overlayMode =
  typeof window !== "undefined"
    ? new URLSearchParams(window.location.search).get("overlay")
    : null;

const rootComponent =
  overlayMode === "region" ? (
    <RegionSelectorOverlay />
  ) : overlayMode === "countdown" ? (
    <CountdownOverlay />
  ) : (
    <App />
  );

createRoot(document.getElementById("root")!).render(
  <StrictMode>{rootComponent}</StrictMode>
);
