<template>
  <div class="p-2">
    <div class="row">
      <!-- Login -->
      <div class="col">
        <div class="row">
          <div class="col-auto">
            <div class="row mb-3">
              <div class="col-auto">
                <img alt="" class="img-key" height="48" width="45" src="@app/assets/img/key.png" />
              </div>
            </div>
          </div>

          <div class="col">
            <div class="d-grid gap-1">
              <div class="d-flex pb-1">
                <p>
                  {{ t('win.user_login.type_username') }}
                </p>
              </div>

              <!-- Username -->
              <div class="row">
                <div class="col-5 align-self-center">
                  <label class="mb-0" for="username"> {{ t('fields.username') }}: </label>
                </div>
                <div class="col">
                  <input id="username" v-model="fields.username" class="d-block" type="text" />
                </div>
              </div>

              <!-- Password -->
              <div class="row">
                <div class="col-5 align-self-center">
                  <label for="password" class="mb-0"> {{ t('fields.password') }}: </label>
                </div>
                <div class="col">
                  <input id="password" v-model="fields.password" class="d-block" type="password" />
                </div>
              </div>

              <div class="row mt-1 align-items-center">
                <div class="col-5 text-start">
                  <a role="button" class="link" @click="openReset">
                    {{ t('win.user_login.btn_forgot_password') }}
                  </a>
                </div>

                <div v-if="!isDesktop" class="col">
                  <win-checkbox v-model="fields.remember">
                    {{ t('win.user_login.remember_me') }}
                  </win-checkbox>
                </div>
              </div>
            </div>
          </div>
        </div>
      </div>

      <!-- Buttons -->
      <div class="col-3">
        <div class="d-flex flex-column gap-2">
          <win-button :disabled="isLoading" class="fw-bold d-block" @click="login">
            {{ t('win.user_login.btn_sign_in') }}
          </win-button>
          <win-button class="d-block" @click="openRegister">
            {{ t('win.user_login.btn_register') }}
          </win-button>
          <win-button class="d-block" @click="closeWindow(Win.USER_LOGIN)">
            {{ t('buttons.cancel') }}
          </win-button>
        </div>
      </div>
    </div>
  </div>
</template>

<script setup lang="ts">
  import { reactive } from 'vue';
  import { useI18n } from 'vue-i18n';
  import { isTauri } from '@app/bridge/desktop.ts';
  import { useWindows } from '@app/composables/useWindows.ts';
  import { useWindowDialogs } from '@app/composables/useWindowDialogs.ts';
  import { type UserLoginForm, Win } from '@app/types';
  import { useAuth } from '@app/composables/useAuth.ts';
  import { setApiToken } from '@app/api';
  import { useApi } from '@app/composables/useApi.ts';
  import { authApi } from '@app/api/auth.api.ts';
  import type { ApiError } from '@app/utils/apiErrorHandler.ts';

  const { t } = useI18n();
  const { openWindow, closeWindow } = useWindows();
  const { showAlert } = useWindowDialogs();
  const isDesktop = isTauri();
  const { execute: loginUser, isLoading } = useApi(isDesktop ? authApi.token : authApi.login);
  const { user } = useAuth();

  const fields: UserLoginForm = reactive({
    username: '',
    password: '',
    remember: false,
  });

  async function login(): Promise<void> {
    if (fields.username.length === 0 || fields.password.length === 0) {
      return showAlert(t('errors.enter_user_pass'), t('errors.error'));
    }

    try {
      const res = await loginUser(fields);
      user.value = res.data;
      if (res.token) {
        setApiToken(res.token);
      }
    } catch (e) {
      showAlert((e as ApiError).message, t('errors.error'));
      return;
    }

    showAlert(t('messages.auth_success'), t('messages.success'), 'info');
    closeWindow(Win.USER_LOGIN);
  }

  function openRegister(): void {
    openWindow(Win.USER_REGISTER);
    closeWindow(Win.USER_LOGIN);
  }

  function openReset(): void {
    openWindow(Win.USER_RESET);
    closeWindow(Win.USER_LOGIN);
  }
</script>

<style lang="scss">
  #window-user-login {
    .img-key {
      width: 45px;
      height: 48px;
    }

    //.login-buttons button {
    //  width: 76px;
    //  display: block;
    //}

    .link {
      display: block;
      padding-bottom: 2px;
    }

    label[for='username']::first-letter,
    label[for='password']::first-letter {
      text-decoration: underline;
    }
  }
</style>
