<script setup lang="ts">
import { computed } from 'vue'
import { Link } from '@inertiajs/vue3'
import { useScreen } from '../../composables/useScreen'
import { __ } from '../../runtime/i18n'
import NoerdScreen from '../../components/NoerdScreen.vue'
import AuthShell from '../../components/auth/AuthShell.vue'
import AuthInput from '../../components/auth/AuthInput.vue'
import AuthCheckbox from '../../components/auth/AuthCheckbox.vue'
import Button from '../../components/ui/Button.vue'
import InputLabel from '../../components/ui/InputLabel.vue'

/** The login screen: module sign-ins (SSO) and the password form. */
const screen = useScreen()
const props = computed(() => screen.props.value)

</script>

<template>
    <AuthShell :title="props.title" :description="props.description" :status="props.status">
        <div v-if="props.loginComponents?.length" class="space-y-3">
            <NoerdScreen v-for="component in props.loginComponents" :key="component.name" :payload="component" />
        </div>
        <div v-if="props.passwordLogin && props.loginComponents?.length" class="relative my-6 flex items-center" aria-hidden="true">
            <div class="flex-grow border-t border-gray-200"></div>
            <span class="mx-3 text-xs text-gray-500">{{ __('or') }}</span>
            <div class="flex-grow border-t border-gray-200"></div>
        </div>
        <form v-if="props.passwordLogin" class="space-y-6" @submit.prevent="screen.call('authenticate')">
            <!-- Email address — or username, while usernames are switched on -->
            <AuthInput name="login" :type="props.usernameLogin ? 'text' : 'email'" :label="props.loginLabel" />

            <!-- Password -->
            <div>
                <div class="flex items-center justify-between">
                    <InputLabel for="password" :value="__('Password')" />
                    <Link v-if="props.forgotPasswordUrl" :href="props.forgotPasswordUrl" class="text-sm font-semibold">
                        {{ __('Forgot password?') }}
                    </Link>
                </div>
                <AuthInput name="password" type="password" />
            </div>

            <!-- Remember Me -->
            <AuthCheckbox name="remember" :label="__('Remember me')" />

            <div>
                <Button type="submit" class="w-full justify-center">
                    {{ __('Log in') }}
                </Button>
            </div>
        </form>
    </AuthShell>
</template>
