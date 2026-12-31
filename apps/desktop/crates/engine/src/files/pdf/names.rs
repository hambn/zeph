//! What glyphs are called, and which letters they are.

const NAMES: &str = "\
     AE Æ AEacute Ǽ Aacute Á Abreve Ă Acircumflex Â Adieresis Ä Agrave À Alpha Α Alphatonos Ά Amacron Ā Aogonek Ą Aring Å Aringacute Ǻ Atilde Ã Beta Β Cacute Ć Ccaron Č \
     Ccedilla Ç Ccircumflex Ĉ Cdotaccent Ċ Chi Χ Dcaron Ď Dcroat Đ Delta Δ Eacute É Ebreve Ĕ Ecaron Ě Ecircumflex Ê Edieresis Ë Edotaccent Ė Egrave È Emacron Ē Eng Ŋ Eogonek \
     Ę Epsilon Ε Epsilontonos Έ Eta Η Etatonos Ή Eth Ð Euro € Gamma Γ Gbreve Ğ Gcaron Ǧ Gcircumflex Ĝ Gdotaccent Ġ H22073 □ Hbar Ħ Hcircumflex Ĥ IJ Ĳ Iacute Í Ibreve Ĭ \
     Icircumflex Î Idieresis Ï Idotaccent İ Ifraktur ℑ Igrave Ì Imacron Ī Iogonek Į Iota Ι Iotadieresis Ϊ Iotatonos Ί Itilde Ĩ Jcircumflex Ĵ Kappa Κ Lacute Ĺ Lambda Λ Lcaron \
     Ľ Ldot Ŀ Lslash Ł Mu Μ Nacute Ń Ncaron Ň Ntilde Ñ Nu Ν OE Œ Oacute Ó Obreve Ŏ Ocircumflex Ô Odieresis Ö Ograve Ò Ohorn Ơ Ohungarumlaut Ő Omacron Ō Omega Ω Omegatonos Ώ \
     Omicron Ο Omicrontonos Ό Oslash Ø Oslashacute Ǿ Otilde Õ Phi Φ Pi Π Psi Ψ Racute Ŕ Rcaron Ř Rfraktur ℜ Rho Ρ Sacute Ś Scaron Š Scedilla Ş Scircumflex Ŝ Sigma Σ Tau Τ \
     Tbar Ŧ Tcaron Ť Theta Θ Thorn Þ Uacute Ú Ubreve Ŭ Ucircumflex Û Udieresis Ü Ugrave Ù Uhorn Ư Uhungarumlaut Ű Umacron Ū Uogonek Ų Upsilon Υ Upsilon1 ϒ Upsilondieresis Ϋ \
     Upsilontonos Ύ Uring Ů Utilde Ũ Wacute Ẃ Wcircumflex Ŵ Wdieresis Ẅ Wgrave Ẁ Xi Ξ Yacute Ý Ycircumflex Ŷ Ydieresis Ÿ Ygrave Ỳ Zacute Ź Zcaron Ž Zdotaccent Ż Zeta Ζ \
     aacute á abreve ă acircumflex â acute ´ acutecomb 0301 adieresis ä ae æ aeacute ǽ agrave à aleph ℵ alpha α alphatonos ά amacron ā ampersand & angle ∠ angleleft 〈 \
     angleright 〉 anoteleia · aogonek ą approxequal ≈ aring å aringacute ǻ arrowboth ↔ arrowdblboth ⇔ arrowdbldown ⇓ arrowdblleft ⇐ arrowdblright ⇒ arrowdblup ⇑ arrowdown ↓ \
     arrowleft ← arrowright → arrowup ↑ arrowupdn ↕ arrowupdnbse ↨ asciicircum ^ asciitilde ~ asterisk * asteriskmath ∗ at @ atilde ã backslash 005C bar | beta β block █ \
     braceleft { braceright } bracketleft [ bracketright ] breve ˘ brokenbar ¦ bullet 2022 cacute ć caron ˇ carriagereturn ↵ ccaron č ccedilla ç ccircumflex ĉ cdotaccent ċ \
     cedilla ¸ cent ¢ chi χ circle ○ circlemultiply ⊗ circleplus ⊕ circumflex ˆ club ♣ colon : colonmonetary ₡ comma , congruent ≅ copyright © currency ¤ dagger 2020 \
     daggerdbl 2021 dcaron ď dcroat đ degree ° delta δ diamond ♦ dieresis ¨ dieresistonos ΅ divide ÷ dkshade ▓ dnblock ▄ dollar $ dong ₫ dotaccent ˙ dotbelowcomb 0323 \
     dotlessi ı dotmath ⋅ eacute é ebreve ĕ ecaron ě ecircumflex ê edieresis ë edotaccent ė egrave è eight 8 element ∈ ellipsis 2026 emacron ē emdash 2014 emptyset ∅ endash \
     2013 eng ŋ eogonek ę epsilon ε epsilon1 ϵ epsilontonos έ equal = equivalence ≡ estimated ℮ eta η etatonos ή eth ð exclam ! exclamdbl ‼ exclamdown ¡ existential ∃ female \
     ♀ ff FB00 ffi FB03 ffl FB04 fi FB01 figuredash 2012 filledbox ■ filledrect ▬ five 5 fiveeighths ⅝ fl FB02 florin ƒ four 4 fraction ⁄ franc ₣ gamma γ gbreve ğ gcaron ǧ gcircumflex ĝ gdotaccent ġ germandbls ß \
     gradient ∇ grave ` gravecomb 0300 greater > greaterequal ≥ guillemotleft « guillemotright » guilsinglleft ‹ guilsinglright › hbar ħ hcircumflex ĥ heart ♥ hookabovecomb \
     0309 house ⌂ hungarumlaut ˝ hyphen - iacute í ibreve ĭ icircumflex î idieresis ï igrave ì ij ĳ imacron ī infinity ∞ integral ∫ integralbt ⌡ integraltp ⌠ intersection ∩ \
     invbullet ◘ invcircle ◙ invsmileface ☻ iogonek į iota ι iotadieresis ϊ iotadieresistonos ΐ iotatonos ί itilde ĩ jcircumflex ĵ kappa κ kgreenlandic ĸ lacute ĺ lambda λ \
     lcaron ľ ldot ŀ less < lessequal ≤ lfblock ▌ lira ₤ logicaland ∧ logicalnot ¬ logicalor ∨ longs ſ lozenge ◊ lslash ł ltshade ░ macron ¯ male ♂ middot · minus − minute ′ \
     mu µ mu1 µ multiply × musicalnote ♪ musicalnotedbl ♫ nacute ń napostrophe ŉ nbspace 00A0 ncaron ň nine 9 nonbreakingspace 00A0 notelement ∉ notequal ≠ notsubset ⊄ \
     ntilde ñ nu ν numbersign # oacute ó obreve ŏ ocircumflex ô odieresis ö oe œ ogonek ˛ ograve ò ohorn ơ ohungarumlaut ő omacron ō omega ω omega1 ϖ omegatonos ώ omicron ο \
     omicrontonos ό one 1 onedotenleader 2024 oneeighth ⅛ onehalf ½ onequarter ¼ onethird ⅓ openbullet ◦ ordfeminine ª ordmasculine º orthogonal ∟ oslash ø oslashacute ǿ \
     otilde õ paragraph ¶ parenleft ( parenright ) partialdiff ∂ percent % period . periodcentered · perpendicular ⊥ perthousand ‰ peseta ₧ phi φ phi1 ϕ pi π plus + \
     plusminus ± prescription ℞ product ∏ propersubset ⊂ propersuperset ⊃ proportional ∝ psi ψ question ? questiondown ¿ quotedbl 0022 quotedblbase 201E quotedblleft 201C \
     quotedblright 201D quoteleft 2018 quotereversed 201B quoteright 2019 quotesinglbase 201A quotesingle ' racute ŕ radical √ rcaron ř reflexsubset ⊆ reflexsuperset ⊇ \
     registered ® revlogicalnot ⌐ rho ρ ring ˚ rtblock ▐ sacute ś scaron š scedilla ş scircumflex ŝ second ″ section § semicolon ; seven 7 seveneighths ⅞ sfthyphen 00AD \
     shade ▒ sigma σ sigma1 ς similar ∼ six 6 slash / smileface ☺ space 0020 spade ♠ sterling £ suchthat ∋ summation ∑ sun ☼ tau τ tbar ŧ tcaron ť therefore ∴ theta θ theta1 \
     ϑ thorn þ three 3 threeeighths ⅜ threequarters ¾ tilde ˜ tildecomb 0303 tonos ΄ trademark ™ triagdn ▼ triaglf ◄ triagrt ► triagup ▲ two 2 twodotenleader 2025 twothirds \
     ⅔ uacute ú ubreve ŭ ucircumflex û udieresis ü ugrave ù uhorn ư uhungarumlaut ű umacron ū underscore _ underscoredbl 2017 union ∪ universal ∀ uogonek ų upblock ▀ upsilon \
     υ upsilondieresis ϋ upsilondieresistonos ΰ upsilontonos ύ uring ů utilde ũ visiblespace ␣ wacute ẃ wcircumflex ŵ wdieresis ẅ weierstrass ℘ wgrave ẁ xi ξ yacute ý \
     ycircumflex ŷ ydieresis ÿ yen ¥ ygrave ỳ zacute ź zcaron ž zdotaccent ż zero 0 zeta ζ";

/// The letter with a name like "eacute", "uni00E9" or "u1F600.alt".
pub fn letter(name: &str) -> Option<char> {
    let n = name.split('.').next().unwrap_or("");
    let mut c = n.chars();
    if let (Some(l), "") = (c.next(), c.as_str()) {
        return Some(l);
    }
    let mut all = NAMES.split_ascii_whitespace();
    while let (Some(one), Some(what)) = (all.next(), all.next()) {
        if one == n {
            let mut c = what.chars();
            return if what.chars().count() == 1 { c.next() } else { char::from_u32(u32::from_str_radix(what, 16).ok()?) };
        }
    }
    let h = n.strip_prefix("uni").or_else(|| n.strip_prefix('u')).filter(|h| h.len() >= 4)?;
    char::from_u32(u32::from_str_radix(h.get(..h.len().min(if n.starts_with("uni") { 4 } else { 6 }))?, 16).ok()?)
}
