const rightToLeft = ["ar", "fa"];
const locale = new Intl.Locale(navigator.language).maximize();
const code =
  locale.language === "zh" && locale.script === "Hant" ? "zh-Hant" : locale.language === "pt" && locale.region === "BR" ? "pt-BR" : locale.language;
let words = {};

if (code !== "en") {
  const response = await fetch(`/lang/${code}.json`);
  if (response.ok) {
    words = await response.json();
    document.documentElement.lang = code;
    document.documentElement.dir = rightToLeft.includes(code) ? "rtl" : "ltr";
  }
}

export const tr = (text, values) => {
  const said = words[text] ?? text;
  return values ? said.replace(/\{(\w+)\}/g, (_, key) => values[key]) : said;
};
