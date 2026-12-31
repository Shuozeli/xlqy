// The forms that talk to the account service of the game server: registering
// and the 礼包码 of the players of 2.0. Questions and answers are
// form-encoded; a password is sent once over HTTPS and kept nowhere.
(function () {
  "use strict";

  function say(form, text, good) {
    var box = form.querySelector(".form-msg");
    box.textContent = text;
    box.className = "form-msg " + (good ? "is-good" : "is-bad");
    box.hidden = !text;
  }

  // What the visitor can put right before anything is sent.
  function mistake(form) {
    var fields = form.elements;
    if (fields.qq && !/^[1-9][0-9]{4,11}$/.test(fields.qq.value.trim())) {
      return "请填写正确的 QQ 号（5–12 位数字，不以 0 开头）";
    }
    if (fields.password2 && fields.password2.value !== fields.password.value) {
      return "两次输入的密码不一样，请重新输入";
    }
    return "";
  }

  function send(form) {
    var body = new URLSearchParams();
    Array.prototype.forEach.call(form.elements, function (field) {
      if (!field.name || field.name === "password2") return;
      body.append(field.name, field.type === "password" ? field.value : field.value.trim());
    });
    return fetch(form.getAttribute("data-api"), {
      method: "POST",
      headers: { "Content-Type": "application/x-www-form-urlencoded;charset=UTF-8" },
      body: body.toString()
    }).then(function (answer) {
      return answer.text();
    }).then(function (text) {
      var answer = new URLSearchParams(text);
      if (!answer.has("ok")) throw new Error("not an answer of the account service");
      return answer;
    });
  }

  function showGift(form, answer) {
    var result = document.getElementById("gift-result");
    document.getElementById("gift-code").textContent = answer.get("code");
    var list = document.getElementById("gift-items");
    list.textContent = "";
    (answer.get("gift") || "").split("、").forEach(function (item) {
      if (!item) return;
      var row = document.createElement("li");
      var money = /^钱×(\d+)$/.exec(item);
      row.textContent = money ? Number(money[1]) / 10000 + " 万钱" : item.replace("×", " × ");
      list.appendChild(row);
    });
    result.hidden = false;
    result.focus();
  }

  Array.prototype.forEach.call(document.querySelectorAll("form[data-api]"), function (form) {
    form.addEventListener("submit", function (event) {
      event.preventDefault();
      var wrong = mistake(form);
      say(form, wrong, false);
      if (wrong) return;
      var button = form.querySelector("button[type=submit]");
      button.disabled = true;
      send(form).then(function (answer) {
        var good = answer.get("ok") === "1";
        if (good && form.id === "gift-form") {
          say(form, "", true);
          showGift(form, answer);
        } else {
          say(form, answer.get("message") || (good ? "成功" : "没有成功，请稍后再试"), good);
        }
        if (good) form.reset();
      }).catch(function () {
        say(form, "连不上账号服务器，请检查网络后再试", false);
      }).then(function () {
        button.disabled = false;
      });
    });
  });

  var copy = document.getElementById("gift-copy");
  if (copy) {
    copy.addEventListener("click", function () {
      var code = document.getElementById("gift-code");
      var done = function () { copy.textContent = "已复制"; };
      var select = function () {
        // Without the clipboard the code is at least selected.
        var range = document.createRange();
        range.selectNodeContents(code);
        var chosen = window.getSelection();
        chosen.removeAllRanges();
        chosen.addRange(range);
        copy.textContent = "已选中，请长按或按 Ctrl+C 复制";
      };
      if (navigator.clipboard) navigator.clipboard.writeText(code.textContent).then(done, select);
      else select();
    });
  }
})();
