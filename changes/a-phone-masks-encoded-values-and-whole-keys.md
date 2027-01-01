### Fixed

- **What a paired phone reads is masked in more spellings.** A vault value or a token written in
  percent-encoding, as a web form writes it, or in HTML character references is masked where it
  stands. A private key is masked from its first line to its last, also where one of the two was cut
  off, and PuTTY and OpenVPN keys are masked too. Of text encoded many times over, a single line is
  shown as `***`; a longer text is not shown, and the phone says to open it on the computer.
