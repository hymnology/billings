\version "2.24.0"
#(set-default-paper-size "a4")
#(set-global-staff-size 16)

\header {
  title = "While shepherds watched their flocks by night"
  poet = "Nahum Tate (1652–1715)"
  meter = "WINCHESTER OLD  CM"
  tagline = ##f
}

global = {
  \key g \major
  \time 4/4
  \set Score.autoBeaming = ##f
  \set Score.forbidBreakBetweenBarLines = ##f
  \override Score.NonMusicalPaperColumn.line-break-permission = ##f
}

soprano = {
    d'4 d'4 g'4 g'4 a'4 b'4 a'4 g'2
    b'4 a'4 g'4 e'4 d'4 d'2 \break
    d'4 g'4 g'4 a'4 b'4 c''4 b'4 a'2
    g'4 a'4 b'4 a'4 g'4 g'2
    \bar "|."
}

verseA = \lyricmode { While shep -- herds watched their flocks by night All seat -- ed on the ground The an -- gel of the Lord came down And glo -- ry shone a -- round }

\score {
  \new ChoirStaff <<
    \new Staff \with { \consists Merge_rests_engraver } <<
      \global
      \new Voice = "soprano" { \soprano }
    >>
    \new Lyrics \with { ignoreMelismata = ##t } \lyricsto "soprano" \verseA
  >>
  \layout {
    indent = 0
    \context { \Lyrics \override LyricSpace.minimum-distance = #1.0 }
  }
}
