import { computed, ref } from 'vue';
import type { User } from '@app/types';
import { useReactions } from '@app/composables/useReactions.ts';
import { hasApiToken, setApiToken } from '@app/api';
import { useApi } from '@app/composables/useApi.ts';
import { userApi } from '@app/api/user.api.ts';
import { isTauri } from '@app/bridge/desktop.ts';

const { execute: getUser } = useApi(userApi.getUser);

const user = ref<User | null>(null);
const resetToken = ref<string | null>(null);

export function useAuth() {
  const { resetReaction } = useReactions();
  const isSigned = computed(() => user.value !== null);

  const fetchUser = async () => {
    if (isTauri() && !hasApiToken()) {
      return;
    }

    try {
      const res = await getUser();
      user.value = res.data;
    } catch {
      if (isTauri()) {
        setApiToken(null);
      }
    }
  };

  const unsetUser = () => {
    resetReaction();
    setApiToken(null);
    user.value = null;
  };

  return { fetchUser, unsetUser, user, isSigned, resetToken };
}
