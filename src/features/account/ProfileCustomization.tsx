import { useState } from "react";
import { Check, Copy, ExternalLink, Palette } from "lucide-react";
import {
  BIO_LIMIT,
  PROFILE_BANNERS,
  PROFILE_FRAMES,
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
import { AccountAvatar } from "../social/accountAvatars";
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
  frame: user.frame ?? "none",
});

function Picker({
  label,
  items,
  value,
  onChange,
  swatch,
}: {
  label: string;
  items: Cosmetic[];
  value: string;
  onChange: (id: string) => void;
  swatch: (item: Cosmetic) => React.ReactNode;
}) {
  return (
    <fieldset className="pc-field">
      <legend>{label}</legend>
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

/** Steam-style profile editor: address, description, theme, banner, frame. */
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
      <Picker
        label={t("Tema")}
        items={PROFILE_THEMES}
        value={draft.theme}
        onChange={(theme) => set({ theme })}
        swatch={(item) => (
          <span
            className="pf-swatch"
            style={{
              background: `linear-gradient(135deg, ${item.swatch[0]} 55%, ${item.swatch[1]} 55%)`,
            }}
          />
        )}
      />
      <Picker
        label={t("Banner")}
        items={PROFILE_BANNERS}
        value={draft.banner}
        onChange={(banner) => set({ banner })}
        swatch={(item) => (
          <span className={`pf-swatch pf-theme-${draft.theme}`}>
            <span className={`pf-banner pf-banner-${item.id}`} />
          </span>
        )}
      />
      <Picker
        label={t("Moldura do ícone")}
        items={PROFILE_FRAMES}
        value={draft.frame}
        onChange={(frame) => set({ frame })}
        swatch={(item) => (
          <span className={`pf-swatch is-frame pf-theme-${draft.theme}`}>
            <span className={`pf-frame pf-frame-${item.id}`}>
              <AccountAvatar avatar={user.avatar} size={28} />
            </span>
          </span>
        )}
      />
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
