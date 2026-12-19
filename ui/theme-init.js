"use strict";
/* Resolve theme + locale before first paint (loaded synchronously
 * in <head>; an external file because the Tauri CSP is script-src
 * 'self', which blocks inline scripts). Preferences: the stored
 * boc.theme ("system" | "light" | "dark"), boc.locale ("en" |
 * "ar"), boc.zoom (whole percent, 75-200; round 184) and
 * boc.wrapLines ("1" wraps long code/diff lines; round 185) and
 * boc.density ("compact" | "comfortable" | "spacious" spacing;
 * round 187), boc.transcriptWidth ("narrow" | "standard" |
 * "wide" | "full" reading column; round 188), boc.motion
 * ("system" | "reduced" | "full" animation; round 189) and
 * boc.contrast ("system" | "standard" | "high" palette
 * strength; round 190), boc.lineNumbers ("on" |
 * "off" code-block gutter; round 192) and
 * boc.tabSize ("2" | "4" | "8" columns per tab
 * stop; round 193), boc.spellcheck
 * ("system" | "on" | "off" composer
 * spellcheck; round 194) and
 * boc.autocorrect ("system" | "on" |
 * "off" composer autocorrect; round
 * 195) and boc.autocomplete
 * ("system" | "on" | "off" composer
 * autocomplete; round 196) and
 * boc.fontSize ("small" | "standard"
 * | "large" | "xlarge" reading font
 * size; round 198) and
 * boc.lineHeight ("compact" |
 * "standard" | "relaxed" reading
 * line height; round 199) and
 * boc.readingFont ("sans" |
 * "serif" | "mono" reading font
 * family; round 200) and
 * boc.paragraphSpacing ("compact" |
 * "standard" | "relaxed" paragraph
 * gap; round 201) and
 * boc.codeSize ("small" |
 * "standard" | "large" | "xlarge"
 * transcript code size; round
 * 202) and boc.headings
 * ("standard" | "large" |
 * "xlarge" transcript heading
 * size; round 203) — UI
 * preferences like the model id, never secrets. Arabic
 * sets lang="ar" dir="rtl" here so the first paint is already
 * right-to-left instead of flipping after app.js loads. app.js owns
 * changing both afterwards and keeps the attributes in sync. */
(function () {
  var pref = "system";
  var locale = "en";
  var zoom = 100;
  var wrapLines = false;
  var density = "comfortable";
  var columnWidth = "standard";
  var motion = "system";
  var contrast = "system";
  var lineNumbers = "off";
  var tabSize = "8";
  var spellcheck = "system";
  var autocorrect = "system";
  var autocomplete = "system";
  var fontSize = "standard";
  var lineHeight = "standard";
  var readingFont = "sans";
  var paragraphSpacing = "standard";
  var codeSize = "standard";
  var headings = "standard";
  try {
    var stored = localStorage.getItem("boc.theme");
    if (stored === "light" || stored === "dark" || stored === "system") pref = stored;
    var storedLocale = localStorage.getItem("boc.locale");
    if (storedLocale === "en" || storedLocale === "ar") locale = storedLocale;
    var storedZoom = Number(localStorage.getItem("boc.zoom"));
    if (Number.isInteger(storedZoom) && storedZoom >= 75 &&
        storedZoom <= 200) zoom = storedZoom;
    wrapLines = localStorage.getItem("boc.wrapLines") === "1";
    var storedDensity = localStorage.getItem("boc.density");
    if (storedDensity === "compact" ||
        storedDensity === "comfortable" ||
        storedDensity === "spacious") density = storedDensity;
    var storedWidth = localStorage.getItem("boc.transcriptWidth");
    if (storedWidth === "narrow" ||
        storedWidth === "standard" ||
        storedWidth === "wide" ||
        storedWidth === "full") columnWidth = storedWidth;
    var storedMotion = localStorage.getItem("boc.motion");
    if (storedMotion === "system" ||
        storedMotion === "reduced" ||
        storedMotion === "full") motion = storedMotion;
    var storedContrast = localStorage.getItem("boc.contrast");
    if (storedContrast === "system" ||
        storedContrast === "standard" ||
        storedContrast === "high") contrast = storedContrast;
    var storedLineNumbers =
      localStorage.getItem("boc.lineNumbers");
    if (storedLineNumbers === "on" ||
        storedLineNumbers === "off") {
      lineNumbers = storedLineNumbers;
    }
    var storedTabSize =
      localStorage.getItem("boc.tabSize");
    if (storedTabSize === "2" ||
        storedTabSize === "4" ||
        storedTabSize === "8") {
      tabSize = storedTabSize;
    }
    var storedSpellcheck =
      localStorage.getItem("boc.spellcheck");
    if (storedSpellcheck === "system" ||
        storedSpellcheck === "on" ||
        storedSpellcheck === "off") {
      spellcheck = storedSpellcheck;
    }
    var storedAutocorrect =
      localStorage.getItem("boc.autocorrect");
    if (storedAutocorrect === "system" ||
        storedAutocorrect === "on" ||
        storedAutocorrect === "off") {
      autocorrect = storedAutocorrect;
    }
    var storedAutocomplete =
      localStorage.getItem("boc.autocomplete");
    if (storedAutocomplete === "system" ||
        storedAutocomplete === "on" ||
        storedAutocomplete === "off") {
      autocomplete = storedAutocomplete;
    }
    var storedFontSize =
      localStorage.getItem("boc.fontSize");
    if (storedFontSize === "small" ||
        storedFontSize === "standard" ||
        storedFontSize === "large" ||
        storedFontSize === "xlarge") {
      fontSize = storedFontSize;
    }
    var storedLineHeight =
      localStorage.getItem("boc.lineHeight");
    if (storedLineHeight === "compact" ||
        storedLineHeight === "standard" ||
        storedLineHeight === "relaxed") {
      lineHeight = storedLineHeight;
    }
    var storedReadingFont =
      localStorage.getItem("boc.readingFont");
    if (storedReadingFont === "sans" ||
        storedReadingFont === "serif" ||
        storedReadingFont === "mono") {
      readingFont = storedReadingFont;
    }
    var storedParagraphSpacing =
      localStorage.getItem("boc.paragraphSpacing");
    if (storedParagraphSpacing === "compact" ||
        storedParagraphSpacing === "standard" ||
        storedParagraphSpacing === "relaxed") {
      paragraphSpacing = storedParagraphSpacing;
    }
    var storedCodeSize =
      localStorage.getItem("boc.codeSize");
    if (storedCodeSize === "small" ||
        storedCodeSize === "standard" ||
        storedCodeSize === "large" ||
        storedCodeSize === "xlarge") {
      codeSize = storedCodeSize;
    }
    var storedHeadings =
      localStorage.getItem("boc.headings");
    if (storedHeadings === "standard" ||
        storedHeadings === "large" ||
        storedHeadings === "xlarge") {
      headings = storedHeadings;
    }
  } catch (e) { /* private mode: fall back to system theme + English */ }
  var dark = pref === "dark" ||
    (pref === "system" && window.matchMedia &&
      window.matchMedia("(prefers-color-scheme: dark)").matches);
  document.documentElement.dataset.theme = dark ? "dark" : "light";
  document.documentElement.dataset.themePref = pref;
  document.documentElement.lang = locale;
  document.documentElement.dir = locale === "ar" ? "rtl" : "ltr";
  document.documentElement.dataset.locale = locale;
  document.documentElement.dataset.zoom = String(zoom);
  document.documentElement.style.zoom = String(zoom / 100);
  document.documentElement.style.setProperty(
    "--ui-zoom", String(zoom / 100));
  document.documentElement.dataset.wrapLines =
    wrapLines ? "on" : "off";
  document.documentElement.dataset.density = density;
  document.documentElement.dataset.columnWidth = columnWidth;
  document.documentElement.dataset.motion = motion;
  document.documentElement.dataset.contrast = contrast;
  document.documentElement.dataset.lineNumbers =
    lineNumbers;
  document.documentElement.dataset.tabSize =
    tabSize;
  /* The composer element does not exist
   * yet; app.js init applies the actual
   * spellcheck attribute from this. */
  document.documentElement.dataset.spellcheck =
    spellcheck;
  /* Same for autocorrect/autocapitalize
   * (round 195): app.js init applies
   * the actual attributes from this. */
  document.documentElement.dataset.autocorrect =
    autocorrect;
  /* Same for autocomplete (round 196):
   * app.js init applies the actual
   * attribute from this. */
  document.documentElement.dataset.autocomplete =
    autocomplete;
  /* Reading font size (round 198):
   * CSS variables keyed off this
   * attribute size the transcript and
   * composer before first paint. */
  document.documentElement.dataset.fontSize =
    fontSize;
  /* Reading line height (round 199):
   * CSS variables keyed off this
   * attribute space the transcript
   * and composer before first paint. */
  document.documentElement.dataset.lineHeight =
    lineHeight;
  /* Reading font family (round 200):
   * CSS variables keyed off this
   * attribute set the transcript and
   * composer face before first paint. */
  document.documentElement.dataset.readingFont =
    readingFont;
  /* Paragraph spacing (round 201):
   * CSS variable keyed off this
   * attribute gaps transcript
   * paragraphs before first paint. */
  document.documentElement.dataset.paragraphSpacing =
    paragraphSpacing;
  /* Code size (round 202): CSS
   * variable keyed off this
   * attribute scales transcript
   * code before first paint. */
  document.documentElement.dataset.codeSize =
    codeSize;
  /* Heading size (round 203): CSS
   * variables keyed off this
   * attribute scale transcript
   * headings before first paint. */
  document.documentElement.dataset.headings =
    headings;
  /* Effective palette: high wins outright, standard
   * never strengthens, system follows the OS
   * prefers-contrast setting (round 190). app.js
   * re-resolves this live when the OS setting or
   * the preference changes. */
  var systemMore = !!(window.matchMedia &&
    window.matchMedia("(prefers-contrast: more)").matches);
  document.documentElement.dataset.contrastEffective =
    contrast === "high" ||
      (contrast === "system" && systemMore)
      ? "high" : "standard";
})();
