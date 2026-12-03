import type { CSSProperties } from "react";
import type { LucideIcon } from "lucide-react";
import { AVATAR_ART, avatarArt } from "../../../shared/accountAvatarArt";
import { t } from "../../i18n";
import { mediaUrl } from "../../services/profileImages";
import "./accountAvatars.css";

// The 15 preset account icons, by the number the server stores (0 to 14).
// Each has its own gradient so friends tell each other apart at a glance.
const LABELS = [
  "Controle",
  "Joystick",
  "Fantasma",
  "Foguete",
  "Estrela",
  "Coração",
  "Coroa",
  "Raio",
  "Chama",
  "Caveira",
  "Espadas",
  "Escudo",
  "Gato",
  "Robô",
  "Diamante",
];
export const ACCOUNT_AVATARS: {
  icon: LucideIcon;
  label: string;
  from: string;
  to: string;
}[] = AVATAR_ART.map((art, index) => ({ ...art, label: LABELS[index] }));

export type PresenceStatus = "online" | "idle" | "offline" | "playing";

export function AccountAvatar({
  avatar,
  image,
  size = 40,
  status,
}: {
  avatar?: number | null;
  /** The player's own picture (/media/<key>); the preset shows without one. */
  image?: string | null;
  size?: number;
  /** A dot in the corner; none for an account without presence. */
  status?: PresenceStatus;
}) {
  const preset = avatarArt(avatar);
  const src = mediaUrl(image);
  const Icon = preset.icon;
  return (
    <span
      className={`account-avatar${status ? " status-" + status : ""}`}
      aria-hidden="true"
      style={
        {
          "--avatar-from": preset.from,
          "--avatar-to": preset.to,
          width: size,
          height: size,
        } as CSSProperties
      }
    >
      {src ? (
        <img src={src} alt="" draggable={false} referrerPolicy="no-referrer" />
      ) : (
        <Icon size={Math.round(size * 0.5)} strokeWidth={2.2} />
      )}
      {status && <i />}
    </span>
  );
}

/** Five by three preset icons; the chosen one is pressed. */
export function AvatarPicker({
  value,
  onChange,
  disabled,
}: {
  value: number;
  onChange: (avatar: number) => void;
  disabled?: boolean;
}) {
  return (
    <div
      className="avatar-picker"
      role="group"
      aria-label={t("Ícone da conta")}
    >
      {ACCOUNT_AVATARS.map((preset, index) => (
        <button
          key={preset.label}
          type="button"
          aria-label={t(preset.label)}
          aria-pressed={value === index}
          title={t(preset.label)}
          disabled={disabled}
          onClick={() => onChange(index)}
        >
          <AccountAvatar avatar={index} size={44} />
        </button>
      ))}
    </div>
  );
}
