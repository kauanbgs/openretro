import { StrictMode } from "react";
import { createRoot } from "react-dom/client";
import { ProfilePage } from "./ProfilePage";
import "../website.css";
import "../../../shared/profileCosmetics.css";
import "./profile.css";

createRoot(document.getElementById("root")!).render(
  <StrictMode>
    <ProfilePage />
  </StrictMode>,
);
