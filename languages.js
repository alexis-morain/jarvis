// Languages Jarvis speaks (interface, voice, answers, notes). The prompts are written in French;
// for any other language the model is told which language to answer and write in.
const LANGUAGES = {
  fr: { fr: "français", en: "French" },
  en: { fr: "anglais", en: "English" },
  es: { fr: "espagnol", en: "Spanish" },
  de: { fr: "allemand", en: "German" },
  it: { fr: "italien", en: "Italian" },
  pt: { fr: "portugais", en: "Portuguese" },
  ru: { fr: "russe", en: "Russian" },
  zh: { fr: "chinois mandarin (simplifié)", en: "Simplified Chinese" },
  ja: { fr: "japonais", en: "Japanese" },
  hi: { fr: "hindi", en: "Hindi" },
  bn: { fr: "bengali", en: "Bengali" },
  ar: { fr: "arabe", en: "Arabic" },
};

const isLanguage = (code) => Object.prototype.hasOwnProperty.call(LANGUAGES, code);
// "espagnol (Spanish)": the French name for the French prompt, the English one so the model cannot misread it
const languageName = (code) => (isLanguage(code) ? `${LANGUAGES[code].fr} (${LANGUAGES[code].en})` : LANGUAGES.fr.fr);
// line added at the end of a French prompt when the user chose another language
const answerIn = (code) =>
  isLanguage(code) && code !== "fr"
    ? `\n\nLANGUE : l'utilisateur a choisi la langue ${languageName(code)}. Réponds et rédige TOUJOURS en ${languageName(code)}, même si ces instructions sont en français.`
    : "";

module.exports = { LANGUAGES, isLanguage, languageName, answerIn };
