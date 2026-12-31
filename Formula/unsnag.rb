# Written by ship/pack.mjs. To install: brew tap Danadev25L/unsnag https://github.com/Danadev25L/unsnag && brew install Danadev25L/unsnag/unsnag
# (the short name alone is not enough, because Homebrew wants to know that you trust this place)
class Unsnag < Formula
  desc "Website that fixes itself for AI agents"
  homepage "https://github.com/Danadev25L/unsnag"
  version "2.0.0"
  license "MIT"

  on_macos do
    on_arm do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.0/unsnag-2.0.0-aarch64-apple-darwin.tar.gz"
      sha256 "efb457509965e588c5f8ce973a9c9c2491cec3032f17c5248456c101f49bf8ec"
    end
    on_intel do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.0/unsnag-2.0.0-x86_64-apple-darwin.tar.gz"
      sha256 "026ee4d10eff77d911e65330452cb07e496e1f8971be573a716a6098ad32d3ad"
    end
  end
  on_linux do
    on_arm do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.0/unsnag-2.0.0-aarch64-unknown-linux-musl.tar.gz"
      sha256 "daf114cb4a4f2bb65b3bcf4f15e76f37a83a15fc77bdfcdd962d8b8b8c905f74"
    end
    on_intel do
      url "https://github.com/Danadev25L/unsnag/releases/download/v2.0.0/unsnag-2.0.0-x86_64-unknown-linux-musl.tar.gz"
      sha256 "18775f3b47de01efd070d0d2693b521ce189dd6b77c3c1500ee2fab9a4b4b97b"
    end
  end

  def install
    bin.install "unsnag"
  end

  test do
    assert_match version.to_s, shell_output("#{bin}/unsnag --version")
  end
end
