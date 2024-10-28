\version "2.18.2" % specify the version of LilyPond

\header {
  title = "Amazing Grace"
  composer = "John Newton"
  poet = "John Newton"
}

\score {
  \new StaffGroup <<
    \new Staff <<
      \clef treble
      \key G \major
      \time 3/4
      \relative c'' {
        \partial 4
        d4 | g2 g4 | a2 g4 | b2 a4 | g2. |
        d4 | g2 g4 | a2 g4 | b2 a4 | g2. |
        b4 | d2 b4 | a2 g4 | a2 b4 | g2. |
        d4 | g2 g4 | a2 g4 | b2 a4 | g2.
      }
    >>
    \new Staff <<
      \clef bass
      \key G \major
      \time 3/4
      \relative c {
        \partial 4
        g4 | g2 b4 | d2 b4 | g2 d4 | b2. |
        g4 | g2 b4 | d2 b4 | g2 d4 | b2. |
        d4 | g2 d4 | b2 g4 | a2 b4 | g2. |
        g4 | g2 b4 | d2 b4 | g2 d4 | b2.
      }
    >>
  >>
  \layout { }
  \midi { }
}
