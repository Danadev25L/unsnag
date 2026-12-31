# Written by ship/pack.mjs. To install: brew tap Danadev25L/unsnag https://github.com/Danadev25L/unsnag && brew install Danadev25L/unsnag/unsnag
# (the short name alone is not enough, because Homebrew wants to know that you trust this place)
class Unsnag < Formula
  desc "Website that fixes itself for AI agents"
  homepage "https://github.com/Danadev25L/unsnag"
  version "2.0.1"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.1/unsnag-2.0.1-aarch64-apple-darwin.tar.gz"
      sha256 "26d94c5b9b378476bf39d032f3f2f09699295098913ea2e6bb751b1ccffb067a"
    end
    on_intel do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.1/unsnag-2.0.1-x86_64-apple-darwin.tar.gz"
      sha256 "06727ded68aee7d2f3bcfe5cca46e898a5a3d7686993adc22628b2d62cf62865"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.1/unsnag-2.0.1-aarch64-unknown-linux-musl.tar.gz"
      sha256 "57f7d1e2acdff588680a1cc036bd202b0656a1b62a51c177bd6d747ff3e3d60c"
    end
    on_intel do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.1/unsnag-2.0.1-x86_64-unknown-linux-musl.tar.gz"
      sha256 "6ba0ff8714f320e373013466b6361f3de77cc08891167981c1608ed9641a4f4d"
    end
  end

  def install
    bin.install "unsnag"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/unsnag --version")
  end
end
