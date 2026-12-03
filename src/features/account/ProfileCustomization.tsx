import { useRef, useState, type ReactNode } from "react";
import {
  Check,
  Copy,
  ExternalLink,
  ImagePlus,
  Palette,
  Trash2,
} from "lucide-react";
import {
  BIO_LIMIT,
  PROFILE_BANNERS,
  PROFILE_THEMES,
  USERNAME_PATTERN,
  profileUrl,
  type Cosmetic,
  type ProfileLook,
} from "../../../shared/profileCosmetics";
import {
  accountApi,
  accountFailure,
  type AccountUser,
} from "../../services/account";
import {
  IMAGE_ACCEPT,
  ImageError,
  mediaUrl,
  prepareImage,
  type ImageKind,
} from "../../services/profileImages";
import { language, t } from "../../i18n";
import "../../../shared/profileCosmetics.css";
import "./ProfileCustomization.css";

/** What the profile editor changes; the profile shows it while editing. */
export interface ProfileDraft extends ProfileLook {
  username: string;
  bio: string;
}
export const draftFrom = (user: AccountUser): ProfileDraft => ({
  username: user.username ?? "",
  bio: user.bio ?? "",
  theme: user.theme ?? "classic",
  banner: user.banner ?? "cover",
});

function Picker({
  label,
  items,
  value,
  onChange,
  swatch,
  own,
}: {
  label: string;
  items: Cosmetic[];
  value: string;
  onChange: (id: string) => void;
  swatch: (item: Cosmetic) => ReactNode;
  /** The player's own picture for this, shown before the presets. */
  own?: ReactNode;
}) {
  return (
    <fieldset className="pc-field">
      <legend>{label}</legend>
      {own}
      <div className="pf-options" role="group" aria-label={label}>
        {items.map((item) => (
          <button
            key={item.id}
            type="button"
            className="pf-option"
            aria-pressed={value === item.id}
            onClick={() => onChange(item.id)}
          >
            {swatch(item)}
            <span>{item.label[language]}</span>
          </button>
        ))}
      </div>
    </fieldset>
  );
}

/** Send a picture of the player's own, or remove it. It is saved at once. */
function OwnPicture({
  kind,
  current,
  help,
  busy,
  onUpload,
  onRemove,
}: {
  kind: ImageKind;
  current: string | null | undefined;
  help: string;
  busy: boolean;
  onUpload: (file: File) => void;
  onRemove: () => void;
}) {
  const input = useRef<HTMLInputElement>(null);
  const src = mediaUrl(current);
  return (
    <div className={`pc-own is-${kind}`}>
      <span className="pc-own-preview" aria-hidden="true">
        {src ? <img src={src} alt="" /> : <ImagePlus size={20} />}
      </span>
      <div>
        <div className="pc-own-actions">
          <button
            type="button"
            className="button secondary"
            disabled={busy}
            onClick={() => input.current?.click()}
          >
            <ImagePlus size={15} />
            {src ? t("Trocar imagem") : t("Enviar minha imagem")}
          </button>
          {src && (
            <button
              type="button"
              className="button secondary"
              disabled={busy}
              onClick={onRemove}
            >
              <Trash2 size={15} />
              {t("Remover")}
            </button>
          )}
        </div>
        <small>
          {src && kind === "banner"
            ? t("Sua imagem está no lugar das opções abaixo.")
            : help}
        </small>
      </div>
      <input
        ref={input}
        type="file"
        accept={IMAGE_ACCEPT}
        hidden
        onChange={(event) => {
          const file = event.target.files?.[0];
          event.target.value = "";
          if (file) onUpload(file);
        }}
      />
    </div>
  );
}

/** Steam-style profile editor: address, description, theme, banner, background. */
export function ProfileCustomization({
  user,
  draft,
  onDraft,
  onClose,
  notify,
}: {
  user: AccountUser;
  draft: ProfileDraft;
  onDraft: (draft: ProfileDraft) => void;
  onClose: () => void;
  notify: (message: string) => void;
}) {
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState("");
  const [uploading, setUploading] = useState(false);
  async function picture(kind: ImageKind, file: File | null) {
    setUploading(true);
    setError("");
    try {
      await accountApi.image(
        kind,
        file ? await prepareImage(file, kind) : null,
      );
      notify(file ? t("Imagem salva.") : t("Imagem removida."));
    } catch (cause) {
      setError(
        cause instanceof ImageError
          ? cause.message
          : accountFailure(cause).message,
      );
    } finally {
      setUploading(false);
    }
  }
  const own = (kind: ImageKind, help: string) => (
    <OwnPicture
      kind={kind}
      current={user[`${kind}Image`]}
      help={help}
      busy={uploading}
      onUpload={(file) => void picture(kind, file)}
      onRemove={() => void picture(kind, null)}
    />
  );
  const set = (patch: Partial<ProfileDraft>) => onDraft({ ...draft, ...patch });
  const username = draft.username.trim().toLowerCase();
  const validName = USERNAME_PATTERN.test(username);
  const bioLength = [...draft.bio.trim()].length;
  const saved = draftFrom(user);
  const changed = (Object.keys(saved) as (keyof ProfileDraft)[]).filter(
    (key) =>
      (key === "username"
        ? username
        : key === "bio"
          ? draft.bio.trim()
          : draft[key]) !== saved[key],
  );
  const link = user.username ? profileUrl(user.username) : null;

  async function save() {
    setBusy(true);
    setError("");
    try {
      await accountApi.profile(
        Object.fromEntries(
          changed.map((key) => [
            key,
            key === "username"
              ? username
              : key === "bio"
                ? draft.bio.trim()
                : draft[key],
          ]),
        ),
      );
      notify(t("Perfil salvo."));
      onClose();
    } catch (cause) {
      setError(accountFailure(cause).message);
    } finally {
      setBusy(false);
    }
  }

  return (
    <form
      className="profile-customization"
      aria-label={t("Personalizar perfil")}
      onSubmit={(event) => {
        event.preventDefault();
        if (changed.length && validName && bioLength <= BIO_LIMIT) void save();
      }}
    >
      <header>
        <Palette size={18} />
        <h3>{t("Personalizar perfil")}</h3>
      </header>
      <label className="pc-field">
        <span>{t("Endereço do perfil público")}</span>
        <span className="pc-address">
          <span aria-hidden="true">openretro.com.br/profile/</span>
          <input
            value={draft.username}
            maxLength={20}
            autoComplete="off"
            spellCheck={false}
            aria-invalid={!validName}
            aria-describedby="pc-username-help"
            onChange={(e) =>
              set({ username: e.target.value.replace(/\s/g, "") })
            }
          />
        </span>
        <small id="pc-username-help" className={validName ? "" : "is-error"}>
          {t("De 3 a 20 letras minúsculas, números ou _.")}
        </small>
      </label>
      {link && (
        <div className="pc-link">
          {user.publicProfile === false ? (
            <small>
              {t("Seu perfil público está desativado em Privacidade.")}
            </small>
          ) : (
            <>
              <button
                type="button"
                className="button secondary"
                onClick={() =>
                  void navigator.clipboard
                    .writeText(link)
                    .then(() => notify(t("Link do perfil copiado.")))
                }
              >
                <Copy size={15} />
                {t("Copiar link")}
              </button>
              <button
                type="button"
                className="button secondary"
                onClick={() =>
                  void accountApi
                    .openProfile(user.username!)
                    .catch((cause) => setError(accountFailure(cause).message))
                }
              >
                <ExternalLink size={15} />
                {t("Abrir perfil público")}
              </button>
            </>
          )}
        </div>
      )}
      <label className="pc-field">
        <span>{t("Descrição")}</span>
        <textarea
          rows={3}
          value={draft.bio}
          placeholder={t("Conte quais jogos você curte, seu console favorito…")}
          aria-invalid={bioLength > BIO_LIMIT}
          onChange={(e) => set({ bio: e.target.value })}
        />
        <small className={bioLength > BIO_LIMIT ? "is-error" : ""}>
          {bioLength}/{BIO_LIMIT}
        </small>
      </label>
      <fieldset className="pc-field">
        <legend>{t("Ícone")}</legend>
        {own(
          "avatar",
          t("Uma foto ou imagem quadrada. No lugar do ícone, para todo mundo."),
        )}
      </fieldset>
      <Picker
        label={t("Tema")}
        items={PROFILE_THEMES}
        value={draft.theme}
        onChange={(theme) => set({ theme })}
        swatch={(item) => (
          <span
            className="pf-swatch"
            style={{
              background: `linear-gradient(135deg, #191919 55%, ${item.swatch[1]} 55%)`,
            }}
          />
        )}
      />
      <Picker
        label={t("Banner")}
        items={PROFILE_BANNERS}
        value={draft.banner}
        onChange={(banner) => set({ banner })}
        own={own(
          "banner",
          t("Uma imagem larga. Ela é cortada em 1500 × 500 pixels."),
        )}
        swatch={(item) => (
          <span className={`pf-swatch pf-theme-${draft.theme}`}>
            <span className={`pf-banner pf-banner-${item.id}`} />
          </span>
        )}
      />
      <fieldset className="pc-field">
        <legend>{t("Fundo do perfil")}</legend>
        {own(
          "background",
          t(
            "Uma imagem grande atrás do perfil, como na Steam. Onde ela acaba, o fundo escurece até o cinza.",
          ),
        )}
      </fieldset>
      {error && (
        <p className="social-banner is-error" role="alert">
          {t(error)}
        </p>
      )}
      <div className="pc-actions">
        <button type="button" className="button secondary" onClick={onClose}>
          {t("Cancelar")}
        </button>
        <button
          type="submit"
          className="button primary"
          disabled={
            busy || !changed.length || !validName || bioLength > BIO_LIMIT
          }
        >
          <Check size={16} />
          {busy ? t("Salvando…") : t("Salvar perfil")}
        </button>
      </div>
    </form>
  );
}
