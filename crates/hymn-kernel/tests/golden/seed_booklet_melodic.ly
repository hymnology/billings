\version "2.24.0"
#(set-default-paper-size "a4")
#(set-global-staff-size 16)

globala = {
  \key g \major
  \time 4/4
  \set Score.autoBeaming = ##f
  \set Score.forbidBreakBetweenBarLines = ##f
  \override Score.NonMusicalPaperColumn.line-break-permission = ##f
}

sopranoa = {
    d''4 b'4 a'4 g'4 b'4 d''4 c''4 b'2
    a'4 b'4 c''4 a'4 a'4 g'2 \break
    b'4 d''4 d''4 c''4 b'4 a'4 b'4 g'2
    a'4 b'4 a'4 d''4 d'4 g'2
    \bar "|."
}

altoa = {
    d'4 d'4 d'4 d'4 d'4 d'4 e'4 d'2
    d'4 d'4 e'4 fis'4 fis'4 d'2
    d'4 d'4 g'4 g'4 g'4 fis'4 g'4 d'2
    d'4 d'4 d'4 d'4 fis'4 g'2
    \bar "|."
}

tenora = {
    b4 g4 a4 b4 d'4 b4 a4 g2
    d'4 d'4 c'4 c'4 d'4 b2
    g4 b4 b4 a4 g4 d'4 d'4 b2
    a4 g4 a4 d'4 d'4 b2
    \bar "|."
}

bassa = {
    g4 d4 d4 g,4 g4 d4 a,4 d2
    d4 g,4 a,4 d4 d4 g,2
    g4 g4 d4 a,4 b,4 d4 g,4 d2
    d4 d4 d4 a,4 d4 g,2
    \bar "|."
}

verseAa = \lyricmode { A -- maz -- ing grace how sweet the sound That saved a wretch like me I once was lost but now am found Was blind but now I see }

globalb = {
  \key g \major
  \time 4/4
  \set Score.autoBeaming = ##f
  \set Score.forbidBreakBetweenBarLines = ##f
  \override Score.NonMusicalPaperColumn.line-break-permission = ##f
}

sopranob = {
    d'4 d'4 g'4 g'4 a'4 b'4 a'4 g'2
    b'4 a'4 g'4 e'4 d'4 d'2 \break
    d'4 g'4 g'4 a'4 b'4 c''4 b'4 a'2
    g'4 a'4 b'4 a'4 g'4 g'2
    \bar "|."
}

verseAb = \lyricmode { While shep -- herds watched their flocks by night All seat -- ed on the ground The an -- gel of the Lord came down And glo -- ry shone a -- round }

\book {
  \header {
    title = "Seed Booklet"
    tagline = ##f
  }
  \bookpart {
    \header { piece = "1" title = "Amazing Grace" }
    \score {
      \new ChoirStaff <<
        \new Staff \with { \consists Merge_rests_engraver } <<
          \globala
          \new Voice = "soprano" { \voiceOne \sopranoa }
          \new Voice = "alto" { \voiceTwo \altoa }
        >>
        \new Lyrics \with { ignoreMelismata = ##t } \lyricsto "soprano" \verseAa
        \new Staff \with { \consists Merge_rests_engraver } <<
          \globala
          \clef bass
          \new Voice = "tenor" { \voiceOne \tenora }
          \new Voice = "bass" { \voiceTwo \bassa }
        >>
      >>
      \layout {
        indent = 0
        \context { \Lyrics \override LyricSpace.minimum-distance = #1.0 }
      }
    }
  }
  \bookpart {
    \header { piece = "2" title = "While shepherds watched their flocks by night" }
    \score {
      \new ChoirStaff <<
        \new Staff \with { \consists Merge_rests_engraver } <<
          \globalb
          \new Voice = "soprano" { \sopranob }
        >>
        \new Lyrics \with { ignoreMelismata = ##t } \lyricsto "soprano" \verseAb
      >>
      \layout {
        indent = 0
        \context { \Lyrics \override LyricSpace.minimum-distance = #1.0 }
      }
    }
  }
  \bookpart {
    \header { title = "Metrical Index" }
    \markup \column {
      \line { \bold "CM" }
      \line { "    " "AZMON" "  " "1" }
      \line { "    " "WINCHESTER OLD" "  " "2" }
    }
  }
  \bookpart {
    \header { title = "Melodic Index" }
    \markup \column {
      \line { \bold "5D5D112321 3216D5D5D 5D" }
      \line { "    " "WINCHESTER OLD" "  " "2" }
      \line { \bold "53213543 234221 3" }
      \line { "    " "AZMON" "  " "1" }
    }
  }
}
