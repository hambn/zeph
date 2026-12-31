//! The names that glyphs have in fonts of type 1 and CFF.

const NAMES: &str = ".notdef space exclam quotedbl numbersign dollar percent ampersand quoteright parenleft parenright asterisk \
     plus comma hyphen period slash zero one two three four five six seven eight nine colon semicolon less equal \
     greater question at A B C D E F G H I J K L M N O P Q R S T U V W X Y Z bracketleft backslash bracketright \
     asciicircum underscore quoteleft a b c d e f g h i j k l m n o p q r s t u v w x y z braceleft bar braceright \
     asciitilde exclamdown cent sterling fraction yen florin section currency quotesingle quotedblleft \
     guillemotleft guilsinglleft guilsinglright fi fl endash dagger daggerdbl periodcentered paragraph bullet \
     quotesinglbase quotedblbase quotedblright guillemotright ellipsis perthousand questiondown grave acute \
     circumflex tilde macron breve dotaccent dieresis ring cedilla hungarumlaut ogonek caron emdash AE ordfeminine \
     Lslash Oslash OE ordmasculine ae dotlessi lslash oslash oe germandbls onesuperior logicalnot mu trademark Eth \
     onehalf plusminus Thorn onequarter divide brokenbar degree thorn threequarters twosuperior registered minus \
     eth multiply threesuperior copyright Aacute Acircumflex Adieresis Agrave Aring Atilde Ccedilla Eacute \
     Ecircumflex Edieresis Egrave Iacute Icircumflex Idieresis Igrave Ntilde Oacute Ocircumflex Odieresis Ograve \
     Otilde Scaron Uacute Ucircumflex Udieresis Ugrave Yacute Ydieresis Zcaron aacute acircumflex adieresis agrave \
     aring atilde ccedilla eacute ecircumflex edieresis egrave iacute icircumflex idieresis igrave ntilde oacute \
     ocircumflex odieresis ograve otilde scaron uacute ucircumflex udieresis ugrave yacute ydieresis zcaron \
     exclamsmall Hungarumlautsmall dollaroldstyle dollarsuperior ampersandsmall Acutesmall parenleftsuperior \
     parenrightsuperior twodotenleader onedotenleader zerooldstyle oneoldstyle twooldstyle threeoldstyle \
     fouroldstyle fiveoldstyle sixoldstyle sevenoldstyle eightoldstyle nineoldstyle commasuperior \
     threequartersemdash periodsuperior questionsmall asuperior bsuperior centsuperior dsuperior esuperior \
     isuperior lsuperior msuperior nsuperior osuperior rsuperior ssuperior tsuperior ff ffi ffl parenleftinferior \
     parenrightinferior Circumflexsmall hyphensuperior Gravesmall Asmall Bsmall Csmall Dsmall Esmall Fsmall Gsmall \
     Hsmall Ismall Jsmall Ksmall Lsmall Msmall Nsmall Osmall Psmall Qsmall Rsmall Ssmall Tsmall Usmall Vsmall \
     Wsmall Xsmall Ysmall Zsmall colonmonetary onefitted rupiah Tildesmall exclamdownsmall centoldstyle Lslashsmall \
     Scaronsmall Zcaronsmall Dieresissmall Brevesmall Caronsmall Dotaccentsmall Macronsmall figuredash \
     hypheninferior Ogoneksmall Ringsmall Cedillasmall questiondownsmall oneeighth threeeighths fiveeighths \
     seveneighths onethird twothirds zerosuperior foursuperior fivesuperior sixsuperior sevensuperior eightsuperior \
     ninesuperior zeroinferior oneinferior twoinferior threeinferior fourinferior fiveinferior sixinferior \
     seveninferior eightinferior nineinferior centinferior dollarinferior periodinferior commainferior Agravesmall \
     Aacutesmall Acircumflexsmall Atildesmall Adieresissmall Aringsmall AEsmall Ccedillasmall Egravesmall \
     Eacutesmall Ecircumflexsmall Edieresissmall Igravesmall Iacutesmall Icircumflexsmall Idieresissmall Ethsmall \
     Ntildesmall Ogravesmall Oacutesmall Ocircumflexsmall Otildesmall Odieresissmall OEsmall Oslashsmall \
     Ugravesmall Uacutesmall Ucircumflexsmall Udieresissmall Yacutesmall Thornsmall Ydieresissmall 001.000 001.001 \
     001.002 001.003 Black Bold Book Light Medium Regular Roman Semibold";

/// How many there are that need not be written in the file.
pub(super) const COMMON: usize = 391;

/// One of those, by its number.
pub(super) fn common(i: usize) -> &'static str {
    NAMES.split(' ').nth(i).unwrap_or("")
}

/// The number of the name that a code has in the usual order.
fn number(code: u8) -> usize {
    const RUNS: [(u8, u8, u8); 14] = [
        (32, 1, 95),
        (161, 96, 15),
        (177, 111, 4),
        (182, 115, 8),
        (191, 123, 1),
        (193, 124, 8),
        (202, 132, 2),
        (205, 134, 4),
        (225, 138, 1),
        (227, 139, 1),
        (232, 140, 4),
        (241, 144, 1),
        (245, 145, 1),
        (248, 146, 4),
    ];
    RUNS.iter().find(|r| code >= r.0 && code - r.0 < r.2).map_or(0, |r| (r.1 + (code - r.0)) as usize)
}

/// What a letter is called when a font says nothing else.
pub fn standard(code: u8) -> &'static str {
    common(number(code))
}
